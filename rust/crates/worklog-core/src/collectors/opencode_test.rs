use super::*;
use crate::clues_contract::{RawRecord, SECRET_PLACEHOLDER};
use crate::db::open_memory;
use crate::purge::meta_get;
use crate::repo;
use crate::time_leaks_contract::{collect_err_key, collect_ok_key};

const DAY: &str = "2026-11-30";
const SINCE_MS: i64 = 1_795_996_800_000; // 2026-11-30T00:00:00Z
const DAY_MS: i64 = 86_400_000;

fn d(day: &str) -> NaiveDate {
    NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap()
}

/// Rows: (id, parent_id, directory) and (id, session_id, type, time_created ms, data).
type Sessions<'a> = &'a [(&'a str, Option<&'a str>, &'a str)];
type Messages<'a> = &'a [(&'a str, &'a str, &'a str, i64, String)];

fn fixture(dir: &Path, sessions: Sessions, messages: Messages) -> std::path::PathBuf {
    let path = dir.join("opencode.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TABLE session_v2 (id TEXT PRIMARY KEY, parent_id TEXT, directory TEXT);
         CREATE TABLE session_message (id TEXT PRIMARY KEY, session_id TEXT, type TEXT,
                                       time_created INTEGER, data TEXT);",
    )
    .unwrap();
    for (id, parent, directory) in sessions {
        db.execute(
            "INSERT INTO session_v2 VALUES (?1, ?2, ?3)",
            rusqlite::params![id, parent, directory],
        )
        .unwrap();
    }
    for (id, session, kind, ts, data) in messages {
        db.execute(
            "INSERT INTO session_message VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![id, session, kind, ts, data],
        )
        .unwrap();
    }
    path
}

fn text(t: &str) -> String {
    serde_json::json!({ "text": t }).to_string()
}

fn run(db: &Path) -> (Connection, CollectReport) {
    let conn = open_memory().unwrap();
    let report = collect_with(&conn, db, d(DAY), d("2026-12-01")).unwrap();
    (conn, report)
}

fn events(conn: &Connection, source: &str) -> Vec<crate::models::Event> {
    repo::load_day_events(conn, DAY)
        .unwrap()
        .into_iter()
        .filter(|e| e.source == source)
        .collect()
}

const ROOT: &[(&str, Option<&str>, &str)] = &[
    ("root", None, "/w/AWS_AI_assessment"),
    ("mid", Some("root"), "/w/other"),
    ("leaf", Some("mid"), "/w/other2"),
];

#[test]
fn typed_messages_become_prompts() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture(
        tmp.path(),
        ROOT,
        &[
            ("m1", "root", "user", SINCE_MS + 1000, text("first")),
            ("m2", "root", "user", SINCE_MS + 2000, text("second")),
            (
                "m3",
                "root",
                "synthetic",
                SINCE_MS + 3000,
                text("not typed"),
            ),
            ("m4", "root", "system", SINCE_MS + 4000, text("not typed")),
        ],
    );
    let (conn, report) = run(&db);
    let got = events(&conn, "claude_turn");
    // Wrong version: counting every non-assistant row (or only the first) breaks the count.
    assert_eq!(got.len(), 2);
    assert_eq!(report.events_written, 2);
    assert_eq!(got[0].source_id, "opencode:m1");
    assert_eq!(got[0].title, "prompt");
    assert_eq!(got[0].project_path.as_deref(), Some("/w/AWS_AI_assessment"));
    assert_eq!(got[0].session_id.as_deref(), Some("root"));
    assert_eq!(got[0].started_at, "2026-11-30T00:00:01+00:00");
    match serde_json::from_str(got[0].raw_json.as_deref().unwrap()).unwrap() {
        RawRecord::ClaudePrompt { session_id, text } => {
            assert_eq!((session_id.as_str(), text.as_str()), ("root", "first"));
        }
        other => panic!("expected ClaudePrompt, got {other:?}"),
    }
}

#[test]
fn helper_prompts_are_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture(
        tmp.path(),
        ROOT,
        &[
            ("h1", "mid", "user", SINCE_MS + 1000, text("helper")),
            // Wrong version: only checking `parent_id.is_none()` of the direct parent's parent.
            ("h2", "leaf", "user", SINCE_MS + 2000, text("nested helper")),
        ],
    );
    let (conn, report) = run(&db);
    assert!(events(&conn, "claude_turn").is_empty());
    assert_eq!(report.events_written, 0);
}

#[test]
fn busy_minutes_roll_up_to_root() {
    let tmp = tempfile::tempdir().unwrap();
    let min = SINCE_MS + 10 * 60_000;
    let db = fixture(
        tmp.path(),
        ROOT,
        &[
            ("a1", "root", "assistant", min + 40_000, "{}".into()),
            ("a2", "leaf", "assistant", min + 5_000, "{}".into()), // grandchild, same minute
            ("a3", "mid", "assistant", min + 60_000 + 1_000, "{}".into()),
            ("u1", "root", "user", min + 2_000, text("typed")),
        ],
    );
    let (conn, _) = run(&db);
    let got = events(&conn, "claude_work");
    // Wrong version: one event per row (3) or per session (3) or ignoring grandchildren.
    assert_eq!(got.len(), 2);
    let minute = (min / 60_000).to_string();
    assert_eq!(got[0].source_id, format!("opencode:root:m{minute}"));
    assert_eq!(got[0].title, "claude working");
    assert_eq!(got[0].details, None);
    assert_eq!(got[0].project_path.as_deref(), Some("/w/AWS_AI_assessment"));
    assert_eq!(got[0].session_id.as_deref(), Some("root"));
    // Timestamp is the earliest row in the minute (a2), not the first listed or last.
    assert_eq!(got[0].started_at, "2026-11-30T00:10:05+00:00");
}

#[test]
fn window_is_respected() {
    let tmp = tempfile::tempdir().unwrap();
    let until_ms = SINCE_MS + DAY_MS;
    let db = fixture(
        tmp.path(),
        ROOT,
        &[
            ("before", "root", "user", SINCE_MS - 1000, text("x")),
            ("at_since", "root", "user", SINCE_MS, text("x")),
            ("last_ok", "root", "user", until_ms - 1, text("x")),
            ("at_until", "root", "user", until_ms, text("x")),
            (
                "w_before",
                "root",
                "assistant",
                SINCE_MS - 1000,
                "{}".into(),
            ),
            ("w_until", "root", "assistant", until_ms, "{}".into()),
        ],
    );
    let (conn, _) = run(&db);
    // Every stored row, any day: the `until` rows land on 2026-12-01 and the
    // `before` rows on 2026-11-29, outside the day view.
    let mut stmt = conn
        .prepare("SELECT source_id FROM events ORDER BY source_id")
        .unwrap();
    let ids: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    // Wrong versions this catches: `>` for since drops at_since; `<=` for until
    // keeps at_until / w_until; a missing filter keeps `before` / `w_before`.
    assert_eq!(
        ids,
        vec![
            "opencode:at_since".to_string(),
            "opencode:last_ok".to_string()
        ]
    );
}

#[test]
fn prompt_text_is_scrubbed_and_capped() {
    let tmp = tempfile::tempdir().unwrap();
    let secret = "sk-abcdefghijklmnopqrstuvwxyz0123456789";
    let big = format!("use {secret} {}", "x".repeat(10 * 1024));
    // "a" then 2-byte chars: byte 2048 falls inside a "þ".
    let icelandic = format!("a{}", "þðæ".repeat(1000));
    let db = fixture(
        tmp.path(),
        ROOT,
        &[
            ("big", "root", "user", SINCE_MS + 1000, text(&big)),
            ("is", "root", "user", SINCE_MS + 2000, text(&icelandic)),
        ],
    );
    let (conn, _) = run(&db);
    let stored = |id: &str| -> String {
        let ev = events(&conn, "claude_turn")
            .into_iter()
            .find(|e| e.source_id == format!("opencode:{id}"))
            .unwrap();
        match serde_json::from_str(ev.raw_json.as_deref().unwrap()).unwrap() {
            RawRecord::ClaudePrompt { text, .. } => text,
            other => panic!("expected ClaudePrompt, got {other:?}"),
        }
    };
    let big_out = stored("big");
    assert!(!big_out.contains(secret));
    assert!(big_out.starts_with(&format!("use {SECRET_PLACEHOLDER} x")));
    // Wrong version: capping before scrubbing, or not capping, or a cap above 2048.
    assert_eq!(big_out.len(), 2048);
    let is_out = stored("is");
    // Byte 2048 is mid-char: boundary-safe cut keeps 2047 bytes. Slicing raw panics;
    // `chars().take(2048)` would keep 4096 bytes.
    assert_eq!(is_out.len(), 2047);
    assert!(icelandic.starts_with(&is_out));
}

#[test]
fn malformed_and_textless_rows_are_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture(
        tmp.path(),
        ROOT,
        &[
            ("bad", "root", "user", SINCE_MS + 1000, "not json".into()),
            ("none", "root", "user", SINCE_MS + 2000, "{}".into()),
            ("empty", "root", "user", SINCE_MS + 2500, text("")),
            ("ok", "root", "user", SINCE_MS + 3000, text("fine")),
        ],
    );
    let (conn, _) = run(&db);
    let ids: Vec<String> = events(&conn, "claude_turn")
        .into_iter()
        .map(|e| e.source_id)
        .collect();
    // Wrong version: unwrap/propagate on bad JSON, or storing an empty prompt (`empty`).
    assert_eq!(ids, vec!["opencode:ok"]);
}

#[test]
fn dangling_parent_and_cycles_terminate() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture(
        tmp.path(),
        &[
            ("orphan", Some("gone"), "/w/orphan"),
            ("c1", Some("c2"), "/w/c"),
            ("c2", Some("c1"), "/w/c"),
            ("nodir", None, ""),
        ],
        &[
            ("o1", "orphan", "assistant", SINCE_MS + 1000, "{}".into()),
            ("c1m", "c1", "assistant", SINCE_MS + 2000, "{}".into()),
            ("n1", "nodir", "assistant", SINCE_MS + 3000, "{}".into()),
            (
                "unk",
                "no-such-session",
                "assistant",
                SINCE_MS + 4000,
                "{}".into(),
            ),
        ],
    );
    let (conn, _) = run(&db);
    let got = events(&conn, "claude_work");
    // Wrong version: unbounded parent walk hangs on the cycle; dangling parent errors.
    assert_eq!(got.len(), 4);
    let path_of = |sid: &str| {
        got.iter()
            .find(|e| e.session_id.as_deref() == Some(sid))
            .map(|e| e.project_path.clone())
    };
    assert_eq!(path_of("orphan"), Some(Some("/w/orphan".to_string())));
    assert_eq!(path_of("nodir"), Some(None));
}

#[test]
fn second_run_adds_no_events() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture(
        tmp.path(),
        ROOT,
        &[
            ("m1", "root", "user", SINCE_MS + 1000, text("a")),
            ("a1", "leaf", "assistant", SINCE_MS + 2000, "{}".into()),
        ],
    );
    let (conn, _) = run(&db);
    let first = repo::count_events(&conn).unwrap();
    collect_with(&conn, &db, d(DAY), d("2026-12-01")).unwrap();
    assert_eq!(first, 2);
    assert_eq!(repo::count_events(&conn).unwrap(), first);
}

#[test]
fn missing_db_is_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = open_memory().unwrap();
    let report = collect_with(&conn, &tmp.path().join("nope.db"), d(DAY), d("2026-12-01")).unwrap();
    assert_eq!(report.events_written, 0);
    assert!(meta_get(&conn, &collect_ok_key("opencode"))
        .unwrap()
        .is_some());
}

#[test]
fn db_is_not_modified() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture(
        tmp.path(),
        ROOT,
        &[("m1", "root", "user", SINCE_MS + 1000, text("a"))],
    );
    let before = std::fs::read(&db).unwrap();
    let mut perms = std::fs::metadata(&db).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&db, perms).unwrap();
    // A read-write open of a read-only file fails, so success proves a read-only open.
    let (_, report) = run(&db);
    assert_eq!(report.events_written, 1);
    assert_eq!(std::fs::read(&db).unwrap(), before);
}

#[test]
fn bad_db_records_health() {
    let tmp = tempfile::tempdir().unwrap();
    let garbage = tmp.path().join("garbage.db");
    std::fs::write(&garbage, "this is not a sqlite file".repeat(100)).unwrap();
    let conn = open_memory().unwrap();
    // Wrong version: swallowing the error into Ok(0).
    assert!(collect_with(&conn, &garbage, d(DAY), d("2026-12-01")).is_err());
    assert!(meta_get(&conn, &collect_err_key("opencode"))
        .unwrap()
        .is_some());
    assert!(meta_get(&conn, &collect_ok_key("opencode"))
        .unwrap()
        .is_none());
}

#[test]
fn missing_table_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("opencode.db");
    Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE unrelated (x INTEGER);")
        .unwrap();
    let conn = open_memory().unwrap();
    // Wrong version: treating a missing table as "no events".
    assert!(collect_with(&conn, &path, d(DAY), d("2026-12-01")).is_err());
}

#[test]
fn readonly_open_is_readonly_on_a_writable_file() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture(tmp.path(), ROOT, &[]);
    let ro = open_readonly(&db).unwrap();
    // Wrong version: SQLITE_OPEN_READ_WRITE (a writable file opens read-write).
    assert!(ro.is_readonly(rusqlite::DatabaseName::Main).unwrap());
}

#[test]
fn parent_walk_stops_after_16_hops() {
    let tmp = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..20).map(|i| format!("c{i}")).collect();
    let sessions: Vec<(&str, Option<&str>, &str)> = (0..20)
        .map(|i| {
            let parent = (i > 0).then(|| names[i - 1].as_str());
            (names[i].as_str(), parent, "/w/chain")
        })
        .collect();
    let db = fixture(
        tmp.path(),
        &sessions,
        &[("deep", "c19", "assistant", SINCE_MS + 1000, "{}".into())],
    );
    let (conn, _) = run(&db);
    let got = events(&conn, "claude_work");
    // c19 -> 16 hops -> c3. Wrong version: a cap of 17 lands on c2, 15 on c4.
    assert_eq!(got[0].session_id.as_deref(), Some("c3"));
}
