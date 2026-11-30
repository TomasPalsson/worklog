//! Stored Tempo ticket lines (spec 011): one line per day and `jira_issue`,
//! with a stored worklog text and an optional hours override. Sibling of
//! `line_text.rs`, deliberately not generalised with it.

use crate::billing::{block_interval, union_seconds};
use crate::billing_round::{round_billable_half_hour, round_to_half_hour};
use crate::clues_contract::LineTextOrigin;
use crate::collectors::tempo::summarize_descriptions;
use crate::models::Block;
use crate::repo;
use crate::tempo_line_contract::{
    LineBilling, SetTempoLineHours, SetTempoLineText, TempoLine, TempoLineKey, HALF_HOUR_SECONDS,
};
use crate::updater::crypto::sha256_hex;
use crate::verdict_contract::LineCheck;
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::BTreeMap;

/// Caller-supplied hours that are not a positive multiple of half an hour;
/// the daemon maps it to 400 by type, not by message.
#[derive(Debug, thiserror::Error)]
#[error("hours override must be a positive multiple of 30 minutes, got {0}s")]
pub struct InvalidHours(pub i64);

struct StoredRow {
    text: Option<String>,
    text_origin: Option<LineTextOrigin>,
    source_hash: Option<String>,
    hours_override_seconds: Option<i64>,
    check_status: Option<LineCheck>,
}

fn stored_row(conn: &Connection, key: &TempoLineKey) -> Result<Option<StoredRow>> {
    conn.query_row(
        "SELECT text, text_origin, source_hash, hours_override_seconds, check_status
           FROM tempo_line_texts WHERE day = ?1 AND jira_issue = ?2",
        params![key.day, key.jira_issue],
        |r| {
            let origin: Option<String> = r.get(1)?;
            Ok(StoredRow {
                text: r.get(0)?,
                text_origin: origin.map(|o| {
                    if o == "manual" {
                        LineTextOrigin::Manual
                    } else {
                        LineTextOrigin::Generated
                    }
                }),
                source_hash: r.get(2)?,
                hours_override_seconds: r.get(3)?,
                check_status: r
                    .get::<_, Option<String>>(4)?
                    .and_then(|s| match s.as_str() {
                        "passed" => Some(LineCheck::Passed),
                        "needs_look" => Some(LineCheck::NeedsLook),
                        _ => None,
                    }),
            })
        },
    )
    .optional()
    .context("stored_row")
}

/// The day's non-personal, ticketed blocks grouped by ticket, in start order.
fn blocks_by_ticket(conn: &Connection, day: &str) -> Result<BTreeMap<String, Vec<Block>>> {
    let mut grouped: BTreeMap<String, Vec<Block>> = BTreeMap::new();
    for block in repo::list_blocks_for_day(conn, day)? {
        if block.is_personal {
            continue;
        }
        match block.jira_issue.clone() {
            Some(issue) if !issue.is_empty() => grouped.entry(issue).or_default().push(block),
            _ => {}
        }
    }
    Ok(grouped)
}

/// The non-personal blocks of one ticket line, in start order.
pub(crate) fn blocks_for_ticket(conn: &Connection, key: &TempoLineKey) -> Result<Vec<Block>> {
    Ok(blocks_by_ticket(conn, &key.day)?
        .remove(&key.jira_issue)
        .unwrap_or_default())
}

fn descriptions_of(blocks: &[Block]) -> Vec<String> {
    blocks
        .iter()
        .filter_map(|block| block.description.as_deref())
        .map(|description| description.trim().to_string())
        .filter(|description| !description.is_empty())
        .collect()
}

fn source_hash(descriptions: &[String]) -> String {
    let mut sorted = descriptions.to_vec();
    sorted.sort();
    sha256_hex(sorted.join("\n").as_bytes())
}

/// APRÓ's own tickets keep the 15-minute floor; everything else bills at
/// least half an hour. Customer or Tempo account only, never project names.
fn is_apro(billing: Option<&LineBilling>) -> bool {
    let Some(b) = billing else { return false };
    let customer: String = b
        .customer
        .as_deref()
        .unwrap_or("")
        .trim()
        .chars()
        .map(|c| match c {
            'ó' | 'Ó' => 'o',
            _ => c.to_ascii_lowercase(),
        })
        .collect();
    // First word only: "APRÓ ehf." is APRÓ, "Aprosoft ehf." is not.
    customer.split_whitespace().next() == Some("apro")
        || b.account_key.to_uppercase().starts_with("APRO-")
}

fn build_line(conn: &Connection, key: &TempoLineKey, blocks: &[Block]) -> Result<TempoLine> {
    let stored = stored_row(conn, key)?;
    let billing = crate::mirres::stored_billing(conn, key)?;
    let seconds = union_seconds(blocks.iter().map(block_interval).collect());
    let union = if is_apro(billing.as_ref()) {
        round_to_half_hour(seconds)
    } else {
        round_billable_half_hour(seconds)
    };
    let override_seconds = stored.as_ref().and_then(|row| row.hours_override_seconds);
    Ok(TempoLine {
        day: key.day.clone(),
        jira_issue: key.jira_issue.clone(),
        text: stored.as_ref().and_then(|row| row.text.clone()),
        text_origin: stored.as_ref().and_then(|row| row.text_origin),
        fallback_text: summarize_descriptions(
            None,
            &key.jira_issue,
            &descriptions_of(blocks),
            "",
            true,
        ),
        union_seconds: union,
        hours_override_seconds: override_seconds,
        effective_seconds: override_seconds.unwrap_or(union),
        check_status: stored.and_then(|row| row.check_status),
        billing,
    })
}

/// One line per distinct ticket among the day's non-personal blocks,
/// sorted by ticket.
pub fn lines_for_day(conn: &Connection, day: &str) -> Result<Vec<TempoLine>> {
    blocks_by_ticket(conn, day)?
        .into_iter()
        .map(|(issue, blocks)| {
            let key = TempoLineKey {
                day: day.to_string(),
                jira_issue: issue,
            };
            build_line(conn, &key, &blocks)
        })
        .collect()
}

/// `None` when no non-personal block has that ticket that day.
pub fn line_for(conn: &Connection, key: &TempoLineKey) -> Result<Option<TempoLine>> {
    let mut grouped = blocks_by_ticket(conn, &key.day)?;
    grouped
        .remove(&key.jira_issue)
        .map(|blocks| build_line(conn, key, &blocks))
        .transpose()
}

pub(crate) fn ensure_row(conn: &Connection, key: &TempoLineKey) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO tempo_line_texts (day, jira_issue, updated_at) VALUES (?1, ?2, ?3)",
        params![key.day, key.jira_issue, Utc::now().to_rfc3339()],
    )
    .context("ensure_row")?;
    Ok(())
}

/// Drops a row left with neither text nor override, and marks the line's
/// already-synced blocks for re-sync.
pub(crate) fn finish_write(conn: &Connection, key: &TempoLineKey) -> Result<()> {
    conn.execute(
        "DELETE FROM tempo_line_texts
          WHERE day = ?1 AND jira_issue = ?2
            AND text IS NULL AND hours_override_seconds IS NULL",
        params![key.day, key.jira_issue],
    )
    .context("finish_write delete")?;
    conn.execute(
        "UPDATE blocks SET dirty = 1
          WHERE day = ?1 AND jira_issue = ?2 AND is_personal = 0
            AND tempo_worklog_id IS NOT NULL AND tempo_worklog_id != ''",
        params![key.day, key.jira_issue],
    )
    .context("finish_write dirty")?;
    Ok(())
}

/// Hand-written text; blank clears it. `None` when the line has no blocks.
pub fn set_text(conn: &Connection, body: &SetTempoLineText) -> Result<Option<TempoLine>> {
    let key = TempoLineKey {
        day: body.day.clone(),
        jira_issue: body.jira_issue.clone(),
    };
    if line_for(conn, &key)?.is_none() {
        return Ok(None);
    }
    ensure_row(conn, &key)?;
    let trimmed = body.text.trim();
    let (text, origin) = if trimmed.is_empty() {
        (None, None)
    } else {
        (Some(trimmed), Some("manual"))
    };
    let summary: Option<String> = conn
        .query_row(
            "SELECT summary FROM jira_tickets WHERE key = ?1",
            [&key.jira_issue],
            |r| r.get(0),
        )
        .optional()?;
    let status = text
        .and_then(|t| crate::line_check::static_check(t, summary.as_deref().unwrap_or("")))
        .map(|_| "needs_look");
    conn.execute(
        "UPDATE tempo_line_texts
            SET text = ?3, text_origin = ?4, source_hash = NULL, check_status = ?5,
                updated_at = ?6
          WHERE day = ?1 AND jira_issue = ?2",
        params![
            key.day,
            key.jira_issue,
            text,
            origin,
            status,
            Utc::now().to_rfc3339()
        ],
    )
    .context("set_text")?;
    finish_write(conn, &key)?;
    line_for(conn, &key)
}

/// Hours override; `None` clears it. Rejects anything but a positive
/// multiple of half an hour before touching the database.
pub fn set_hours(conn: &Connection, body: &SetTempoLineHours) -> Result<Option<TempoLine>> {
    check_hours(body)?;
    let key = TempoLineKey {
        day: body.day.clone(),
        jira_issue: body.jira_issue.clone(),
    };
    if line_for(conn, &key)?.is_none() {
        return Ok(None);
    }
    write_hours(conn, &key, body.seconds)?;
    line_for(conn, &key)
}

/// Like `set_hours` but for a day whose blocks may not exist yet: the
/// override waits in the row and applies once a block lands on the line.
pub fn pin_hours(conn: &Connection, body: &SetTempoLineHours) -> Result<()> {
    check_hours(body)?;
    let key = TempoLineKey {
        day: body.day.clone(),
        jira_issue: body.jira_issue.clone(),
    };
    write_hours(conn, &key, body.seconds)
}

/// APRÓ absence tickets (vacation, paid leave, sickness): logged as the exact
/// 7,85 h workday (or what fills a mixed day up to it), not in half hours.
const ABSENCE_TICKETS: [&str; 5] = ["APRO-2", "APRO-3", "APRO-10", "APRO-11", "APRO-12"];

fn check_hours(body: &SetTempoLineHours) -> Result<()> {
    let exact_ok = ABSENCE_TICKETS.contains(&body.jira_issue.as_str());
    match body.seconds {
        Some(s) if s <= 0 => Err(InvalidHours(s).into()),
        Some(s) if !exact_ok && s % HALF_HOUR_SECONDS != 0 => Err(InvalidHours(s).into()),
        _ => Ok(()),
    }
}

fn write_hours(conn: &Connection, key: &TempoLineKey, seconds: Option<i64>) -> Result<()> {
    ensure_row(conn, key)?;
    conn.execute(
        "UPDATE tempo_line_texts SET hours_override_seconds = ?3, updated_at = ?4
          WHERE day = ?1 AND jira_issue = ?2",
        params![key.day, key.jira_issue, seconds, Utc::now().to_rfc3339()],
    )
    .context("set_hours")?;
    finish_write(conn, key)
}

/// `(key, descriptions, source_hash)` for every line with no text or a
/// generated text whose descriptions changed. `force` returns only that
/// line, even when its text is hand-written.
pub fn pending_generation(
    conn: &Connection,
    day: &str,
    force: Option<&TempoLineKey>,
) -> Result<Vec<(TempoLineKey, Vec<String>, String)>> {
    let mut pending = Vec::new();
    for (issue, blocks) in blocks_by_ticket(conn, day)? {
        let key = TempoLineKey {
            day: day.to_string(),
            jira_issue: issue,
        };
        let descriptions = descriptions_of(&blocks);
        let hash = source_hash(&descriptions);
        let wanted = match force {
            Some(forced) => forced == &key,
            None => match stored_row(conn, &key)? {
                Some(StoredRow {
                    text: Some(_),
                    text_origin: Some(LineTextOrigin::Manual),
                    ..
                }) => false,
                Some(StoredRow {
                    text: Some(_),
                    source_hash,
                    ..
                }) => source_hash.as_deref() != Some(hash.as_str()),
                _ => true,
            },
        };
        if wanted {
            pending.push((key, descriptions, hash));
        }
    }
    Ok(pending)
}

/// Stores generated text; a hand-written text is kept unless `force`.
pub fn commit_generated(
    conn: &Connection,
    key: &TempoLineKey,
    text: &str,
    source_hash: &str,
    force: bool,
) -> Result<()> {
    let manual =
        stored_row(conn, key)?.is_some_and(|row| row.text_origin == Some(LineTextOrigin::Manual));
    if manual && !force {
        return Ok(());
    }
    ensure_row(conn, key)?;
    conn.execute(
        "UPDATE tempo_line_texts
            SET text = ?3, text_origin = 'generated', source_hash = ?4,
                check_status = NULL, updated_at = ?5
          WHERE day = ?1 AND jira_issue = ?2",
        params![
            key.day,
            key.jira_issue,
            text,
            source_hash,
            Utc::now().to_rfc3339()
        ],
    )
    .context("commit_generated")?;
    finish_write(conn, key)
}

/// Records a generated line's text check (FR-19); a hand-written line is
/// never checked (FR-21) and a missing line is left missing.
pub fn set_check(conn: &Connection, key: &TempoLineKey, status: Option<LineCheck>) -> Result<()> {
    let value = status.map(|s| match s {
        LineCheck::Passed => "passed",
        LineCheck::NeedsLook => "needs_look",
    });
    conn.execute(
        "UPDATE tempo_line_texts SET check_status = ?3
          WHERE day = ?1 AND jira_issue = ?2
            AND text IS NOT NULL AND text_origin = 'generated'",
        params![key.day, key.jira_issue, value],
    )
    .context("set_check")?;
    Ok(())
}

#[path = "tempo_lines_test.rs"]
#[cfg(test)]
mod tests;
