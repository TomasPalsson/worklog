//! OpenCode collector.
//!
//! OpenCode keeps its history in `~/.local/share/opencode/opencode.db`
//! (`session_v2` for chats, `session_message` for their messages). Prompts
//! the Owner typed in a top-level chat become `claude_turn` events; each
//! minute with assistant activity in a chat or its helper chats becomes one
//! `claude_work` event on the top-level chat's folder. Both reuse the Claude
//! event kinds, told apart by an `opencode:` source_id prefix.

use anyhow::{Context, Result};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::clues_contract::{RawRecord, TOOL_OUTPUT_CAP_BYTES};
use crate::models::Event;
use crate::repo;
use crate::scrub;

use super::CollectReport;

const SOURCE: &str = "opencode";
const MAX_PARENT_HOPS: usize = 16;

/// Collect from the default database (`~/.local/share/opencode/opencode.db`).
pub fn collect(conn: &Connection, since: NaiveDate, until: NaiveDate) -> Result<CollectReport> {
    let Some(home) = dirs::home_dir() else {
        return Ok(CollectReport {
            source: SOURCE,
            ..Default::default()
        });
    };
    collect_with(
        conn,
        &home.join(".local/share/opencode/opencode.db"),
        since,
        until,
    )
}

/// Collect from an explicit database path. A missing file is not an error.
pub fn collect_with(
    conn: &Connection,
    db_path: &Path,
    since: NaiveDate,
    until: NaiveDate,
) -> Result<CollectReport> {
    let res = read_db(conn, db_path, since, until);
    let health = res.as_ref().map(|_| ()).map_err(|e| format!("{e:#}"));
    if let Err(e) = crate::collect_health::record(
        conn,
        SOURCE,
        health.as_ref().map(|_| ()).map_err(|m| m.as_str()),
    ) {
        eprintln!("worklog: recording {SOURCE} health failed: {e}");
    }
    res
}

fn open_readonly(db_path: &Path) -> Result<Connection> {
    Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("opening {}", db_path.display()))
}

struct Chat {
    parent_id: Option<String>,
    directory: String,
}

fn read_db(
    conn: &Connection,
    db_path: &Path,
    since: NaiveDate,
    until: NaiveDate,
) -> Result<CollectReport> {
    let mut report = CollectReport {
        source: SOURCE,
        ..Default::default()
    };
    if !db_path.exists() {
        return Ok(report);
    }
    let since_ms = since.and_time(NaiveTime::MIN).and_utc().timestamp() * 1000;
    let until_ms = until.and_time(NaiveTime::MIN).and_utc().timestamp() * 1000;

    let db = open_readonly(db_path)?;
    let chats = load_chats(&db)?;

    let mut stmt = db.prepare(
        "SELECT id, session_id, type, time_created, data FROM session_message
          WHERE type IN ('user', 'assistant') AND time_created >= ?1 AND time_created < ?2
          ORDER BY time_created, id",
    )?;
    let rows = stmt.query_map([since_ms, until_ms], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, Option<String>>(4)?,
        ))
    })?;

    // (root chat, unix minute) -> first assistant row's time in that minute.
    let mut minutes: BTreeMap<(String, i64), DateTime<Utc>> = BTreeMap::new();
    for row in rows {
        let (id, session_id, kind, ms, data) = row?;
        let Some(ts) = DateTime::from_timestamp_millis(ms) else {
            continue;
        };
        let root = root_of(&chats, &session_id);
        if kind == "assistant" {
            minutes
                .entry((root.to_string(), ts.timestamp() / 60))
                .or_insert(ts);
            continue;
        }
        if root != session_id {
            continue;
        }
        let Some(text) = data
            .and_then(|d| serde_json::from_str::<Value>(&d).ok())
            .and_then(|v| v.get("text").and_then(Value::as_str).map(str::to_owned))
            .filter(|t| !t.is_empty())
        else {
            continue;
        };
        let raw = RawRecord::ClaudePrompt {
            session_id: root.to_string(),
            text: cap_bytes(scrub::scrub_secrets(&text), TOOL_OUTPUT_CAP_BYTES),
        };
        let ev = Event {
            project_path: project_path(&chats, root),
            session_id: Some(root.to_string()),
            raw_json: serde_json::to_string(&raw).ok(),
            ..Event::minimal(
                "claude_turn",
                format!("opencode:{id}"),
                ts.to_rfc3339(),
                "prompt",
            )
        };
        repo::upsert_event(conn, &ev)?;
        report.events_written += 1;
    }

    for ((root, minute), first) in minutes {
        let ev = Event {
            project_path: project_path(&chats, &root),
            session_id: Some(root.clone()),
            ..Event::minimal(
                "claude_work",
                format!("opencode:{root}:m{minute}"),
                first.to_rfc3339(),
                "claude working",
            )
        };
        repo::upsert_event(conn, &ev)?;
        report.events_written += 1;
    }
    Ok(report)
}

fn load_chats(db: &Connection) -> Result<HashMap<String, Chat>> {
    let mut stmt = db.prepare("SELECT id, parent_id, directory FROM session_v2")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            Chat {
                parent_id: r.get(1)?,
                directory: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The top-level chat of `id`: follow `parent_id` until a chat has none, its
/// parent is unknown, or the hop limit is hit.
fn root_of<'a>(chats: &'a HashMap<String, Chat>, id: &'a str) -> &'a str {
    let mut cur = id;
    for _ in 0..MAX_PARENT_HOPS {
        match chats.get(cur).and_then(|c| c.parent_id.as_deref()) {
            Some(parent) if chats.contains_key(parent) => cur = parent,
            _ => break,
        }
    }
    cur
}

fn project_path(chats: &HashMap<String, Chat>, root: &str) -> Option<String> {
    chats
        .get(root)
        .map(|c| c.directory.clone())
        .filter(|d| !d.is_empty())
}

fn cap_bytes(mut s: String, max_bytes: usize) -> String {
    if s.len() > max_bytes {
        let mut cut = max_bytes;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
    }
    s
}

#[cfg(test)]
#[path = "opencode_test.rs"]
mod tests;
