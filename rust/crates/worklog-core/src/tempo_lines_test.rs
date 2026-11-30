//! Tests for T005 — stored Tempo ticket lines (spec 011, B6, B7).

use super::*;
use crate::db;
use rusqlite::params;

const DAY: &str = "2026-09-30";

fn seed_block(
    conn: &Connection,
    issue: Option<&str>,
    started_at: &str,
    duration_seconds: i64,
    description: Option<&str>,
) -> i64 {
    conn.execute(
        "INSERT INTO blocks (day, jira_issue, started_at, ended_at, duration_seconds, description)
         VALUES (?1, ?2, ?3, ?3, ?4, ?5)",
        params![DAY, issue, started_at, duration_seconds, description],
    )
    .unwrap();
    conn.last_insert_rowid()
}

fn key(issue: &str) -> TempoLineKey {
    TempoLineKey {
        day: DAY.to_string(),
        jira_issue: issue.to_string(),
    }
}

fn mark_synced(conn: &Connection, block_id: i64, tempo_id: &str) {
    conn.execute(
        "UPDATE blocks SET tempo_worklog_id = ?2 WHERE id = ?1",
        params![block_id, tempo_id],
    )
    .unwrap();
}

fn dirty_of(conn: &Connection, block_id: i64) -> i64 {
    conn.query_row("SELECT dirty FROM blocks WHERE id = ?1", [block_id], |r| {
        r.get(0)
    })
    .unwrap()
}

fn row_count(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM tempo_line_texts", [], |r| r.get(0))
        .unwrap()
}

fn text_body(issue: &str, text: &str) -> SetTempoLineText {
    SetTempoLineText {
        day: DAY.to_string(),
        jira_issue: issue.to_string(),
        text: text.to_string(),
    }
}

fn hours_body(issue: &str, seconds: Option<i64>) -> SetTempoLineHours {
    SetTempoLineHours {
        day: DAY.to_string(),
        jira_issue: issue.to_string(),
        seconds,
    }
}

#[test]
fn lines_for_day_unions_overlaps_and_skips_personal_and_unticketed() {
    let conn = db::open_memory().unwrap();
    // 10:00-10:30 and 10:15-11:00 overlap: union is 10:00-11:00 = 3600s.
    seed_block(
        &conn,
        Some("APRO-2"),
        "2026-09-30T10:00:00Z",
        1800,
        Some("Alpha"),
    );
    seed_block(
        &conn,
        Some("APRO-2"),
        "2026-09-30T10:15:00Z",
        2700,
        Some("Beta"),
    );
    // 10 minutes with no stored billing is not APRO, so it rounds up to 30.
    seed_block(
        &conn,
        Some("APRO-1"),
        "2026-09-30T12:00:00Z",
        600,
        Some("Solo"),
    );
    let personal = seed_block(&conn, Some("APRO-3"), "2026-09-30T13:00:00Z", 3600, None);
    conn.execute(
        "UPDATE blocks SET is_personal = 1 WHERE id = ?1",
        [personal],
    )
    .unwrap();
    seed_block(&conn, None, "2026-09-30T14:00:00Z", 3600, None);
    seed_block(&conn, Some(""), "2026-09-30T15:00:00Z", 3600, None);

    let lines = lines_for_day(&conn, DAY).unwrap();

    let keys: Vec<&str> = lines.iter().map(|l| l.jira_issue.as_str()).collect();
    assert_eq!(keys, ["APRO-1", "APRO-2"]);
    assert_eq!(lines[0].union_seconds, 1800);
    assert_eq!(lines[0].fallback_text, "Solo");
    assert_eq!(lines[1].union_seconds, 3600);
    assert_eq!(lines[1].effective_seconds, 3600);
    assert_eq!(lines[1].fallback_text, "Alpha; Beta");
    assert_eq!(lines[1].text, None);
    assert_eq!(lines[1].text_origin, None);
}

#[test]
fn line_for_is_none_without_blocks_for_that_ticket() {
    let conn = db::open_memory().unwrap();
    seed_block(&conn, Some("APRO-1"), "2026-09-30T10:00:00Z", 1800, None);
    assert!(line_for(&conn, &key("APRO-9")).unwrap().is_none());
    assert!(line_for(&conn, &key("APRO-1")).unwrap().is_some());
}

#[test]
fn set_hours_validates_and_override_drives_effective_seconds() {
    let conn = db::open_memory().unwrap();
    seed_block(&conn, Some("APRO-1"), "2026-09-30T10:00:00Z", 3600, None);
    for bad in [0, -1800, 2700, 1] {
        set_hours(&conn, &hours_body("APRO-1", Some(bad)))
            .expect_err("only positive multiples of 1800 are valid");
    }
    assert_eq!(row_count(&conn), 0, "nothing written on rejection");

    let line = set_hours(&conn, &hours_body("APRO-1", Some(5400)))
        .unwrap()
        .unwrap();
    assert_eq!(line.union_seconds, 3600);
    assert_eq!(line.hours_override_seconds, Some(5400));
    assert_eq!(line.effective_seconds, 5400);

    let cleared = set_hours(&conn, &hours_body("APRO-1", None))
        .unwrap()
        .unwrap();
    assert_eq!(cleared.effective_seconds, 3600);
    assert_eq!(row_count(&conn), 0, "empty row is deleted");

    assert!(set_hours(&conn, &hours_body("APRO-9", Some(1800)))
        .unwrap()
        .is_none());
    assert_eq!(row_count(&conn), 0);
}

#[test]
fn set_text_stores_manual_blank_clears_and_dirties_only_synced_blocks() {
    let conn = db::open_memory().unwrap();
    let synced = seed_block(&conn, Some("APRO-1"), "2026-09-30T10:00:00Z", 1800, None);
    mark_synced(&conn, synced, "77");
    let empty_id = seed_block(&conn, Some("APRO-1"), "2026-09-30T11:00:00Z", 1800, None);
    mark_synced(&conn, empty_id, "");
    let unsynced = seed_block(&conn, Some("APRO-1"), "2026-09-30T12:00:00Z", 1800, None);
    let other_ticket = seed_block(&conn, Some("APRO-2"), "2026-09-30T13:00:00Z", 1800, None);
    mark_synced(&conn, other_ticket, "78");

    let line = set_text(&conn, &text_body("APRO-1", "  Wrote the report  "))
        .unwrap()
        .unwrap();
    assert_eq!(line.text.as_deref(), Some("Wrote the report"));
    assert_eq!(line.text_origin, Some(LineTextOrigin::Manual));
    assert_eq!(dirty_of(&conn, synced), 1);
    assert_eq!(dirty_of(&conn, empty_id), 0);
    assert_eq!(dirty_of(&conn, unsynced), 0);
    assert_eq!(dirty_of(&conn, other_ticket), 0);

    let cleared = set_text(&conn, &text_body("APRO-1", "   "))
        .unwrap()
        .unwrap();
    assert_eq!(cleared.text, None);
    assert_eq!(cleared.text_origin, None);
    assert_eq!(row_count(&conn), 0);

    assert!(set_text(&conn, &text_body("APRO-9", "x"))
        .unwrap()
        .is_none());
}

#[test]
fn clearing_text_keeps_the_row_while_an_override_remains() {
    let conn = db::open_memory().unwrap();
    seed_block(&conn, Some("APRO-1"), "2026-09-30T10:00:00Z", 1800, None);
    set_hours(&conn, &hours_body("APRO-1", Some(3600))).unwrap();
    set_text(&conn, &text_body("APRO-1", "Mine")).unwrap();
    let line = set_text(&conn, &text_body("APRO-1", "")).unwrap().unwrap();
    assert_eq!(line.text, None);
    assert_eq!(line.hours_override_seconds, Some(3600));
    assert_eq!(row_count(&conn), 1);
}

#[test]
fn pending_generation_covers_missing_and_stale_generated_text_only() {
    let conn = db::open_memory().unwrap();
    let block = seed_block(
        &conn,
        Some("APRO-1"),
        "2026-09-30T10:00:00Z",
        1800,
        Some(" Alpha "),
    );
    seed_block(
        &conn,
        Some("APRO-1"),
        "2026-09-30T11:00:00Z",
        1800,
        Some("Beta"),
    );
    seed_block(
        &conn,
        Some("APRO-2"),
        "2026-09-30T12:00:00Z",
        1800,
        Some("Gamma"),
    );
    set_text(&conn, &text_body("APRO-2", "Hand written")).unwrap();

    let pending = pending_generation(&conn, DAY, None).unwrap();
    assert_eq!(pending.len(), 1);
    let (pending_key, descriptions, hash) = &pending[0];
    assert_eq!(pending_key, &key("APRO-1"));
    assert_eq!(descriptions, &["Alpha".to_string(), "Beta".to_string()]);

    commit_generated(&conn, &key("APRO-1"), "Summary", hash, false).unwrap();
    let line = line_for(&conn, &key("APRO-1")).unwrap().unwrap();
    assert_eq!(line.text.as_deref(), Some("Summary"));
    assert_eq!(line.text_origin, Some(LineTextOrigin::Generated));
    assert!(pending_generation(&conn, DAY, None).unwrap().is_empty());

    conn.execute(
        "UPDATE blocks SET description = 'Alpha changed' WHERE id = ?1",
        [block],
    )
    .unwrap();
    let stale = pending_generation(&conn, DAY, None).unwrap();
    assert_eq!(stale.len(), 1);
    assert_ne!(&stale[0].2, hash, "changed descriptions change the hash");
}

#[test]
fn source_hash_ignores_block_order_and_whitespace() {
    let conn = db::open_memory().unwrap();
    seed_block(
        &conn,
        Some("APRO-1"),
        "2026-09-30T10:00:00Z",
        1800,
        Some("Beta"),
    );
    seed_block(
        &conn,
        Some("APRO-1"),
        "2026-09-30T11:00:00Z",
        1800,
        Some("Alpha"),
    );
    let first = pending_generation(&conn, DAY, None).unwrap()[0].2.clone();
    conn.execute(
        "UPDATE blocks SET description = ' ' || description || ' '",
        [],
    )
    .unwrap();
    conn.execute(
        "UPDATE blocks SET started_at = CASE started_at
            WHEN '2026-09-30T10:00:00Z' THEN '2026-09-30T11:00:00Z'
            ELSE '2026-09-30T10:00:00Z' END",
        [],
    )
    .unwrap();
    assert_eq!(pending_generation(&conn, DAY, None).unwrap()[0].2, first);
}

#[test]
fn manual_text_survives_generation_unless_forced() {
    let conn = db::open_memory().unwrap();
    seed_block(
        &conn,
        Some("APRO-1"),
        "2026-09-30T10:00:00Z",
        1800,
        Some("Alpha"),
    );
    set_text(&conn, &text_body("APRO-1", "Hand written")).unwrap();

    commit_generated(&conn, &key("APRO-1"), "Model text", "hash", false).unwrap();
    let kept = line_for(&conn, &key("APRO-1")).unwrap().unwrap();
    assert_eq!(kept.text.as_deref(), Some("Hand written"));
    assert_eq!(kept.text_origin, Some(LineTextOrigin::Manual));

    let forced = pending_generation(&conn, DAY, Some(&key("APRO-1"))).unwrap();
    assert_eq!(forced.len(), 1);
    assert_eq!(forced[0].0, key("APRO-1"));
    commit_generated(&conn, &key("APRO-1"), "Model text", &forced[0].2, true).unwrap();
    let replaced = line_for(&conn, &key("APRO-1")).unwrap().unwrap();
    assert_eq!(replaced.text.as_deref(), Some("Model text"));
    assert_eq!(replaced.text_origin, Some(LineTextOrigin::Generated));
}

#[test]
fn commit_generated_keeps_override_and_dirties_synced_blocks() {
    let conn = db::open_memory().unwrap();
    let synced = seed_block(
        &conn,
        Some("APRO-1"),
        "2026-09-30T10:00:00Z",
        1800,
        Some("Alpha"),
    );
    mark_synced(&conn, synced, "77");
    set_hours(&conn, &hours_body("APRO-1", Some(3600))).unwrap();
    conn.execute("UPDATE blocks SET dirty = 0", []).unwrap();

    commit_generated(&conn, &key("APRO-1"), "Summary", "h", false).unwrap();

    let line = line_for(&conn, &key("APRO-1")).unwrap().unwrap();
    assert_eq!(line.hours_override_seconds, Some(3600));
    assert_eq!(line.text.as_deref(), Some("Summary"));
    assert_eq!(dirty_of(&conn, synced), 1);
}

fn line_billing(account_key: &str, customer: Option<&str>, project: Option<&str>) -> LineBilling {
    LineBilling {
        account_key: account_key.into(),
        project: project.map(Into::into),
        project_type: None,
        class: crate::tempo_line_contract::BillingClass::Billable,
        warning: None,
        customer: customer.map(Into::into),
        details: None,
    }
}

/// Union seconds of a 10-minute block on `issue` once `billing` is stored.
fn union_with(issue: &str, billing: Option<LineBilling>) -> i64 {
    let conn = db::open_memory().unwrap();
    seed_block(&conn, Some(issue), "2026-09-30T10:00:00Z", 600, None);
    if let Some(b) = billing {
        crate::mirres::store_day(&conn, DAY, &[(issue.to_string(), b)]).unwrap();
    }
    line_for(&conn, &key(issue)).unwrap().unwrap().union_seconds
}

#[test]
fn short_work_on_a_billable_line_rounds_up_to_half_an_hour() {
    // unfetched billing and a non-APRO customer both get the half-hour floor
    assert_eq!(union_with("ACME-1", None), 1800);
    assert_eq!(
        union_with("ACME-1", Some(line_billing("ACME-1", Some("Acme"), None))),
        1800
    );
}

#[test]
fn apro_lines_keep_the_fifteen_minute_floor() {
    // Customer spellings; a non-APRO account key so only the customer can match.
    for customer in ["APRO", "apró", "Apró", " APRÓ ehf."] {
        assert_eq!(
            union_with("X-1", Some(line_billing("X-1", Some(customer), None))),
            0,
            "{customer}"
        );
    }
    // Blank customer but APRO- account (Mirres rows with an empty customer).
    for customer in [None, Some("")] {
        assert_eq!(
            union_with(
                "SJUKRA-1",
                Some(line_billing("APRO-SJUKRA", customer, None))
            ),
            0
        );
        assert_eq!(
            union_with(
                "SJUKRA-1",
                Some(line_billing("apro-sjukra", customer, None))
            ),
            0
        );
    }
}

#[test]
fn project_name_never_makes_a_line_apro() {
    assert_eq!(
        union_with(
            "X-1",
            Some(line_billing("X-1", Some("Acme"), Some("APRO · Internal")))
        ),
        1800
    );
}

#[test]
fn is_apro_rejects_lookalikes_and_missing_billing() {
    assert!(!is_apro(None));
    assert!(!is_apro(Some(&line_billing(
        "APROX",
        Some("Aprilia"),
        None
    ))));
    assert!(!is_apro(Some(&line_billing("APRO", None, None)))); // account needs the "APRO-" separator
    assert!(!is_apro(Some(&line_billing("X-1", Some("The Apro"), None)))); // starts_with, not contains
    assert!(is_apro(Some(&line_billing("X-1", Some("apro"), None))));
    // A different customer whose name merely starts with "apro" is not APRÓ.
    assert!(!is_apro(Some(&line_billing(
        "X-1",
        Some("Aprosoft ehf."),
        None
    ))));
    assert!(!is_apro(Some(&line_billing("X-1", Some("Aprocon"), None))));
    assert!(is_apro(Some(&line_billing(
        "X-1",
        Some(" Apró ehf. "),
        None
    ))));
}

#[test]
fn pin_hours_rejects_invalid_seconds_without_writing() {
    let conn = db::open_memory().unwrap();
    // 0 catches `< 0`; 2700 and 1 catch a missing modulo check; -1800 catches a missing sign check.
    for bad in [0, -1800, 2700, 1] {
        let err = pin_hours(&conn, &hours_body("APRO-1", Some(bad))).expect_err("invalid hours");
        assert!(err.downcast_ref::<InvalidHours>().is_some(), "{bad}");
    }
    assert_eq!(row_count(&conn), 0);
}

#[test]
fn pin_hours_takes_exact_hours_only_on_absence_tickets() {
    let conn = db::open_memory().unwrap();
    // 7,85 h on sick leave (APRO-10) and vacation (APRO-2) is the APRÓ day; a work ticket keeps half hours.
    pin_hours(&conn, &hours_body("APRO-10", Some(28_260))).expect("absence takes 7,85 h");
    pin_hours(&conn, &hours_body("APRO-2", Some(28_260))).expect("vacation takes 7,85 h");
    let err =
        pin_hours(&conn, &hours_body("APRO-1", Some(28_260))).expect_err("work stays half-hour");
    assert!(err.downcast_ref::<InvalidHours>().is_some());
    // Still positive only, even on absence (catches dropping the sign check for the exception).
    for bad in [0, -60] {
        let err = pin_hours(&conn, &hours_body("APRO-10", Some(bad))).expect_err("invalid hours");
        assert!(err.downcast_ref::<InvalidHours>().is_some(), "{bad}");
    }
    assert_eq!(row_count(&conn), 2);
}

#[test]
fn pin_hours_before_any_block_applies_once_a_block_lands() {
    let conn = db::open_memory().unwrap();
    // A "line must exist" check (as in set_hours) would drop this pin.
    pin_hours(&conn, &hours_body("APRO-1", Some(1800))).unwrap();
    assert_eq!(row_count(&conn), 1);
    assert!(lines_for_day(&conn, DAY).unwrap().is_empty());

    seed_block(&conn, Some("APRO-1"), "2026-09-30T10:00:00Z", 3600, None);
    let line = line_for(&conn, &key("APRO-1")).unwrap().unwrap();
    assert_eq!(line.union_seconds, 3600);
    assert_eq!(line.hours_override_seconds, Some(1800));
    assert_eq!(line.effective_seconds, 1800);
}

#[test]
fn pin_hours_survives_blocks_changing_and_repin_replaces() {
    let conn = db::open_memory().unwrap();
    seed_block(&conn, Some("APRO-1"), "2026-09-30T10:00:00Z", 3600, None);
    pin_hours(&conn, &hours_body("APRO-1", Some(1800))).unwrap();
    seed_block(&conn, Some("APRO-1"), "2026-09-30T12:00:00Z", 3600, None);
    let line = line_for(&conn, &key("APRO-1")).unwrap().unwrap();
    assert_eq!(line.union_seconds, 7200);
    assert_eq!(line.effective_seconds, 1800, "pin wins over grown union");

    pin_hours(&conn, &hours_body("APRO-1", Some(5400))).unwrap();
    let line = line_for(&conn, &key("APRO-1")).unwrap().unwrap();
    assert_eq!(line.effective_seconds, 5400);
    assert_eq!(row_count(&conn), 1, "re-pin updates, never duplicates");
}

#[test]
fn pin_hours_none_clears_and_deletes_empty_row_even_without_blocks() {
    let conn = db::open_memory().unwrap();
    pin_hours(&conn, &hours_body("APRO-1", Some(1800))).unwrap();
    pin_hours(&conn, &hours_body("APRO-1", None)).unwrap();
    assert_eq!(row_count(&conn), 0, "finish_write drops the empty row");
}

#[test]
fn pin_hours_none_keeps_row_that_still_has_text() {
    let conn = db::open_memory().unwrap();
    seed_block(&conn, Some("APRO-1"), "2026-09-30T10:00:00Z", 3600, None);
    set_text(&conn, &text_body("APRO-1", "hand written")).unwrap();
    pin_hours(&conn, &hours_body("APRO-1", Some(1800))).unwrap();
    pin_hours(&conn, &hours_body("APRO-1", None)).unwrap();
    let line = line_for(&conn, &key("APRO-1")).unwrap().unwrap();
    assert_eq!(line.text.as_deref(), Some("hand written"));
    assert_eq!(line.hours_override_seconds, None);
}

#[test]
fn pin_hours_marks_synced_blocks_dirty_only_for_that_line() {
    let conn = db::open_memory().unwrap();
    let synced = seed_block(&conn, Some("APRO-1"), "2026-09-30T10:00:00Z", 3600, None);
    mark_synced(&conn, synced, "T-1");
    let unsynced = seed_block(&conn, Some("APRO-1"), "2026-09-30T12:00:00Z", 3600, None);
    let other = seed_block(&conn, Some("APRO-2"), "2026-09-30T10:00:00Z", 3600, None);
    mark_synced(&conn, other, "T-2");
    pin_hours(&conn, &hours_body("APRO-1", Some(1800))).unwrap();
    assert_eq!(dirty_of(&conn, synced), 1);
    assert_eq!(dirty_of(&conn, unsynced), 0);
    assert_eq!(dirty_of(&conn, other), 0, "sibling ticket untouched");
}

fn status_of(conn: &Connection, issue: &str) -> Option<String> {
    conn.query_row(
        "SELECT check_status FROM tempo_line_texts WHERE jira_issue = ?1",
        [issue],
        |r| r.get(0),
    )
    .unwrap()
}

fn seed_summary(conn: &Connection, issue: &str, summary: &str) {
    conn.execute(
        "INSERT INTO jira_tickets (key, summary) VALUES (?1, ?2)",
        params![issue, summary],
    )
    .unwrap();
}

#[test]
fn tempo_lines_manual_save_keeps_a_rule_breaking_text_and_flags_it() {
    // catches: rewriting the text, or leaving check_status NULL
    let conn = db::open_memory().unwrap();
    seed_block(&conn, Some("B-bad"), "2026-09-30T10:00:00Z", 1800, None);
    let line = set_text(&conn, &text_body("B-bad", "Unnu í Slack rás"))
        .unwrap()
        .unwrap();
    assert_eq!(line.text.as_deref(), Some("Unnu í Slack rás"));
    assert_eq!(line.check_status, Some(LineCheck::NeedsLook));
}

#[test]
fn tempo_lines_manual_save_copying_the_ticket_summary_is_flagged() {
    // catches: looking the summary up under the wrong key, or not at all
    let conn = db::open_memory().unwrap();
    seed_block(&conn, Some("B-1"), "2026-09-30T10:00:00Z", 1800, None);
    seed_summary(&conn, "B-1", "Hertz - Greiningarfundur");
    let line = set_text(&conn, &text_body("B-1", "hertz - greiningarfundur"))
        .unwrap()
        .unwrap();
    assert_eq!(line.check_status, Some(LineCheck::NeedsLook));
}

#[test]
fn tempo_lines_manual_save_of_a_clean_text_is_never_marked_passed() {
    // catches: Passed for unchecked text, or a stale flag surviving the edit
    let conn = db::open_memory().unwrap();
    seed_block(&conn, Some("B-1"), "2026-09-30T10:00:00Z", 1800, None);
    set_text(&conn, &text_body("B-1", "Unnu í Slack rás")).unwrap();
    let line = set_text(&conn, &text_body("B-1", "Lagaði villu í innskráningu"))
        .unwrap()
        .unwrap();
    assert_eq!(line.check_status, None);
    assert_eq!(status_of(&conn, "B-1"), None);
}
