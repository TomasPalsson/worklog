//! Apply engine for the audit (spec 029): the stale check, one step at a
//! time, and the 8h day scale. The daemon owns ticket creation and the
//! per-finding outcome; this module only edits blocks and pins.

use std::collections::HashMap;

use anyhow::{anyhow, bail, Result};
use rusqlite::Connection;

use crate::audit_contract::{
    ApplyResult, BlockFingerprint, BlockRef, Step, TicketRef, HALF_HOUR_SECONDS, REASON_DAY_FULL,
    REASON_NO_TICKETS, REASON_STALE, TARGET_DAY_SECONDS,
};
use crate::block_service;
use crate::repo;
use crate::tempo_line_contract::{SetTempoLineHours, SetTempoLineText, TempoLineKey};
use crate::tempo_lines;

/// What earlier steps of one finding produced, for later steps to name.
#[derive(Debug, Default)]
pub struct ApplyCtx {
    pub result: ApplyResult,
    created: HashMap<usize, String>,
    splits: HashMap<usize, (i64, i64)>,
}

impl ApplyCtx {
    pub fn record_created(&mut self, step: usize, key: String) {
        self.result.done.push(format!("created {key}"));
        self.result.created_keys.push(key.clone());
        self.created.insert(step, key);
    }
}

/// True when any expected block is gone or differs from what the
/// assistant saw.
pub fn is_stale(conn: &Connection, expect: &[BlockFingerprint]) -> Result<bool> {
    for fp in expect {
        let fresh = repo::get_block(conn, fp.block_id)?.is_some_and(|b| {
            b.started_at == fp.started_at
                && b.ended_at == fp.ended_at
                && b.jira_issue == fp.jira_issue
        });
        if !fresh {
            return Ok(true);
        }
    }
    Ok(false)
}

/// New pinned totals for the ticked tickets so the day reaches `target`.
/// `current` is every ticket line of the day with its effective seconds.
pub fn scale_pins(
    current: &[(String, i64)],
    ticked: &[String],
    target: i64,
) -> Result<Vec<(String, i64)>, &'static str> {
    let mut ticked: Vec<&String> = ticked.iter().collect();
    let mut seen = std::collections::HashSet::new();
    ticked.retain(|k| seen.insert(*k));
    if ticked.is_empty() {
        return Err(REASON_NO_TICKETS);
    }
    // Only whole half hours go on work tickets: an exact absence pin (e.g. 7,85 h)
    // can leave a sub-half-hour gap that nothing may fill.
    let missing = target - current.iter().map(|(_, s)| s).sum::<i64>();
    let extra = missing / HALF_HOUR_SECONDS * HALF_HOUR_SECONDS;
    if extra <= 0 {
        return Err(REASON_DAY_FULL);
    }
    let own = |key: &String| {
        current
            .iter()
            .find(|(k, _)| k == key)
            .map_or(0, |(_, s)| *s)
    };
    let mut weights: Vec<i64> = ticked.iter().map(|k| own(k)).collect();
    if weights.iter().all(|w| *w == 0) {
        weights.fill(1);
    }
    let total_weight: i64 = weights.iter().sum();
    let mut shares: Vec<i64> = weights
        .iter()
        .map(|w| (extra * w / total_weight) / HALF_HOUR_SECONDS * HALF_HOUR_SECONDS)
        .collect();
    let leftover = extra - shares.iter().sum::<i64>();
    let largest = (0..weights.len()).fold(
        0,
        |best, i| if weights[i] > weights[best] { i } else { best },
    );
    shares[largest] += leftover;
    Ok(ticked
        .into_iter()
        .zip(shares)
        .map(|(key, share)| (key.clone(), own(key) + share))
        .filter(|(_, pin)| *pin >= HALF_HOUR_SECONDS)
        .collect())
}

fn block_id(ctx: &ApplyCtx, block: &BlockRef) -> Result<i64> {
    let half = |step: &usize| {
        ctx.splits
            .get(step)
            .copied()
            .ok_or_else(|| anyhow!("step {} did not split a block", step + 1))
    };
    match block {
        BlockRef::Id { id } => Ok(*id),
        BlockRef::SplitHead { step } => Ok(half(step)?.0),
        BlockRef::SplitTail { step } => Ok(half(step)?.1),
    }
}

fn ticket_key(ctx: &ApplyCtx, ticket: &TicketRef) -> Result<String> {
    match ticket {
        TicketRef::Key { key } => Ok(key.clone()),
        TicketRef::Created { step } => ctx
            .created
            .get(step)
            .cloned()
            .ok_or_else(|| anyhow!("step {} did not create a ticket", step + 1)),
    }
}

fn pin(conn: &Connection, day: &str, key: &str, seconds: Option<i64>) -> Result<()> {
    tempo_lines::pin_hours(
        conn,
        &SetTempoLineHours {
            day: day.to_string(),
            jira_issue: key.to_string(),
            seconds,
        },
    )
}

/// Runs one step. `CreateTicket` is the daemon's job and is refused here.
pub fn run_step(
    conn: &Connection,
    ctx: &mut ApplyCtx,
    index: usize,
    step: &Step,
    scale_tickets: &[String],
) -> Result<()> {
    let line = match step {
        Step::Assign { block, ticket } => {
            let id = block_id(ctx, block)?;
            let key = ticket.as_ref().map(|t| ticket_key(ctx, t)).transpose()?;
            block_service::assign_ticket(conn, id, key.as_deref())?;
            format!("block {id} → {}", key.as_deref().unwrap_or("no ticket"))
        }
        Step::Split {
            block,
            first_minutes,
        } => {
            let id = block_id(ctx, block)?;
            let out = block_service::split_block(conn, id, *first_minutes)?;
            ctx.splits.insert(index, (out.first.id, out.second.id));
            ctx.result.new_block_ids.push(out.second.id);
            format!(
                "block {id} split at {first_minutes} min, new block {}",
                out.second.id
            )
        }
        Step::Duration { block, minutes } => {
            let id = block_id(ctx, block)?;
            block_service::set_duration(conn, id, *minutes)?;
            format!("block {id} set to {minutes} min")
        }
        Step::Describe { block, description } => {
            let id = block_id(ctx, block)?;
            block_service::set_description(conn, id, description)?;
            format!("block {id} described")
        }
        Step::Personal { block, is_personal } => {
            let id = block_id(ctx, block)?;
            block_service::set_personal(conn, id, *is_personal)?;
            format!("block {id} personal: {is_personal}")
        }
        Step::PinHours {
            day,
            ticket,
            seconds,
        } => {
            let key = ticket_key(ctx, ticket)?;
            pin(conn, day, &key, *seconds)?;
            match seconds {
                Some(s) => format!("{key} on {day} pinned to {} min", s / 60),
                None => format!("{key} on {day} unpinned"),
            }
        }
        Step::LineText {
            day,
            ticket,
            was,
            text,
        } => {
            let key = ticket_key(ctx, ticket)?;
            let line_key = TempoLineKey {
                day: day.clone(),
                jira_issue: key.clone(),
            };
            if let Some(line) = tempo_lines::line_for(conn, &line_key)? {
                if line.text != *was {
                    bail!(REASON_STALE);
                }
            }
            let body = SetTempoLineText {
                day: day.clone(),
                jira_issue: key.clone(),
                text: text.clone(),
            };
            if tempo_lines::set_text(conn, &body)?.is_none() {
                bail!("no blocks for {key} on {day}");
            }
            format!("line text set for {key}")
        }
        Step::ScaleDay { day, candidates } => {
            if let Some(stray) = scale_tickets.iter().find(|t| !candidates.contains(t)) {
                bail!("{stray} is not a candidate for {day}");
            }
            let lines = tempo_lines::lines_for_day(conn, day)?;
            let current: Vec<(String, i64)> = lines
                .into_iter()
                .map(|l| (l.jira_issue, l.effective_seconds))
                .collect();
            let pins = scale_pins(&current, scale_tickets, TARGET_DAY_SECONDS)
                .map_err(|reason| anyhow!(reason))?;
            for (key, seconds) in &pins {
                pin(conn, day, key, Some(*seconds))?;
            }
            format!("{day} scaled to 8h across {} tickets", pins.len())
        }
        Step::CreateTicket { .. } => bail!("tickets are created by the daemon, not run_step"),
    };
    ctx.result.done.push(line);
    Ok(())
}

#[path = "audit_apply_test.rs"]
#[cfg(test)]
mod tests;
