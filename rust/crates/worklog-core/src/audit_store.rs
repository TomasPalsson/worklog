//! Stored audits (spec 029): an audit of a period with findings, the Owner's
//! notes and the outcome of applying each finding.

use crate::audit_contract::{
    ApplyResult, Audit, AuditListItem, AuditPeriod, BlockRef, Finding, FindingStatus, NewAudit,
    NewFinding, PeriodKind, Step, TicketRef, CHECK_IDS, REASON_NOT_OPEN,
};
use anyhow::{anyhow, bail, Context, Result};
use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};

fn status_text(status: FindingStatus) -> &'static str {
    match status {
        FindingStatus::Open => "open",
        FindingStatus::Applied => "applied",
        FindingStatus::Failed => "failed",
        FindingStatus::Stale => "stale",
    }
}

fn status_from_text(text: &str) -> Result<FindingStatus> {
    Ok(match text {
        "open" => FindingStatus::Open,
        "applied" => FindingStatus::Applied,
        "failed" => FindingStatus::Failed,
        "stale" => FindingStatus::Stale,
        other => bail!("unknown finding status {other:?}"),
    })
}

fn period_kind_text(kind: PeriodKind) -> &'static str {
    match kind {
        PeriodKind::Day => "day",
        PeriodKind::Week => "week",
        PeriodKind::BillingPeriod => "billing_period",
    }
}

fn period_kind_from_text(text: &str) -> Result<PeriodKind> {
    Ok(match text {
        "day" => PeriodKind::Day,
        "week" => PeriodKind::Week,
        "billing_period" => PeriodKind::BillingPeriod,
        other => bail!("unknown period kind {other:?}"),
    })
}

fn check_block_ref(steps: &[Step], index: usize, block: &BlockRef) -> Result<()> {
    let step = match block {
        BlockRef::Id { .. } => return Ok(()),
        BlockRef::SplitHead { step } | BlockRef::SplitTail { step } => *step,
    };
    if step >= index || !matches!(steps[step], Step::Split { .. }) {
        bail!("step {index}: split reference {step} must point to an earlier split step");
    }
    Ok(())
}

fn check_ticket_ref(steps: &[Step], index: usize, ticket: &TicketRef) -> Result<()> {
    if let TicketRef::Created { step } = ticket {
        if *step >= index || !matches!(steps[*step], Step::CreateTicket { .. }) {
            bail!("step {index}: created reference {step} must point to an earlier create-ticket step");
        }
    }
    Ok(())
}

fn validate_finding(finding: &NewFinding) -> Result<()> {
    if !CHECK_IDS.contains(&finding.check.as_str()) {
        bail!("unknown check {:?}", finding.check);
    }
    let steps = &finding.steps;
    for (index, step) in steps.iter().enumerate() {
        match step {
            Step::Assign { block, ticket } => {
                check_block_ref(steps, index, block)?;
                if let Some(ticket) = ticket {
                    check_ticket_ref(steps, index, ticket)?;
                }
            }
            Step::Split { block, .. }
            | Step::Duration { block, .. }
            | Step::Describe { block, .. }
            | Step::Personal { block, .. } => check_block_ref(steps, index, block)?,
            Step::PinHours { ticket, .. } | Step::LineText { ticket, .. } => {
                check_ticket_ref(steps, index, ticket)?
            }
            Step::CreateTicket { .. } | Step::ScaleDay { .. } => {}
        }
    }
    Ok(())
}

pub fn create_audit(conn: &Connection, new: &NewAudit) -> Result<Audit> {
    for finding in &new.findings {
        validate_finding(finding)?;
    }
    let created_at = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    let tx = conn.unchecked_transaction().context("create_audit begin")?;
    tx.execute(
        "INSERT INTO audits (created_at, period_kind, period_start, period_end, summary)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            created_at,
            period_kind_text(new.period.kind),
            new.period.start,
            new.period.end,
            serde_json::to_string(&new.summary)?,
        ],
    )
    .context("insert audit")?;
    let audit_id = tx.last_insert_rowid();
    for finding in &new.findings {
        tx.execute(
            "INSERT INTO audit_findings (audit_id, day, check_id, title, evidence, steps, expect)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                audit_id,
                finding.day,
                finding.check,
                finding.title,
                serde_json::to_string(&finding.evidence)?,
                serde_json::to_string(&finding.steps)?,
                serde_json::to_string(&finding.expect)?,
            ],
        )
        .context("insert finding")?;
    }
    tx.commit().context("create_audit commit")?;
    get_audit(conn, audit_id)?.ok_or_else(|| anyhow!("audit {audit_id} vanished after insert"))
}

pub fn list_audits(conn: &Connection) -> Result<Vec<AuditListItem>> {
    let mut statement = conn.prepare(
        "SELECT a.id, a.created_at, a.period_kind, a.period_start, a.period_end,
                COUNT(f.id),
                COALESCE(SUM(f.status = 'open'), 0),
                COALESCE(SUM(f.note IS NOT NULL), 0)
           FROM audits a LEFT JOIN audit_findings f ON f.audit_id = a.id
          GROUP BY a.id ORDER BY a.id DESC",
    )?;
    let rows = statement.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, u32>(5)?,
            r.get::<_, u32>(6)?,
            r.get::<_, u32>(7)?,
        ))
    })?;
    let mut items = Vec::new();
    for row in rows {
        let (id, created_at, kind, start, end, findings, open, noted) = row?;
        items.push(AuditListItem {
            id,
            created_at,
            period: AuditPeriod {
                kind: period_kind_from_text(&kind)?,
                start,
                end,
            },
            findings,
            open,
            noted,
        });
    }
    Ok(items)
}

const FINDING_COLUMNS: &str = "id, audit_id, day, check_id, title, evidence, steps, expect,
                               note, status, result, error";

fn finding_from_row(r: &rusqlite::Row) -> rusqlite::Result<Result<Finding>> {
    let id: i64 = r.get(0)?;
    let audit_id: i64 = r.get(1)?;
    let day: String = r.get(2)?;
    let check: String = r.get(3)?;
    let title: String = r.get(4)?;
    let evidence: String = r.get(5)?;
    let steps: String = r.get(6)?;
    let expect: String = r.get(7)?;
    let note: Option<String> = r.get(8)?;
    let status: String = r.get(9)?;
    let result: Option<String> = r.get(10)?;
    let error: Option<String> = r.get(11)?;
    Ok((|| {
        Ok(Finding {
            id,
            audit_id,
            day,
            check,
            title,
            evidence: serde_json::from_str(&evidence)?,
            steps: serde_json::from_str(&steps)?,
            expect: serde_json::from_str(&expect)?,
            note,
            status: status_from_text(&status)?,
            result: result.map(|text| serde_json::from_str(&text)).transpose()?,
            error,
        })
    })())
}

fn get_finding(conn: &Connection, finding_id: i64) -> Result<Option<Finding>> {
    conn.query_row(
        &format!("SELECT {FINDING_COLUMNS} FROM audit_findings WHERE id = ?1"),
        [finding_id],
        finding_from_row,
    )
    .optional()
    .context("get_finding")?
    .transpose()
}

pub fn get_audit(conn: &Connection, audit_id: i64) -> Result<Option<Audit>> {
    let head = conn
        .query_row(
            "SELECT created_at, period_kind, period_start, period_end, summary
               FROM audits WHERE id = ?1",
            [audit_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()
        .context("get_audit")?;
    let Some((created_at, kind, start, end, summary)) = head else {
        return Ok(None);
    };
    let mut statement = conn.prepare(&format!(
        "SELECT {FINDING_COLUMNS} FROM audit_findings WHERE audit_id = ?1 ORDER BY day, id"
    ))?;
    let findings = statement
        .query_map([audit_id], finding_from_row)?
        .map(|row| row?)
        .collect::<Result<Vec<_>>>()?;
    Ok(Some(Audit {
        id: audit_id,
        created_at,
        period: AuditPeriod {
            kind: period_kind_from_text(&kind)?,
            start,
            end,
        },
        summary: serde_json::from_str(&summary)?,
        findings,
    }))
}

/// Blank or `None` clears the note. `None` back when the finding is missing.
pub fn set_note(conn: &Connection, finding_id: i64, note: Option<&str>) -> Result<Option<Finding>> {
    let stored = note.filter(|text| !text.trim().is_empty());
    conn.execute(
        "UPDATE audit_findings SET note = ?1 WHERE id = ?2",
        params![stored, finding_id],
    )
    .context("set_note")?;
    get_finding(conn, finding_id)
}

/// Replaces an open finding in place; the Owner's note stays. `None` back when
/// the finding is missing; any other status is refused with `REASON_NOT_OPEN`.
pub fn update_finding(
    conn: &Connection,
    finding_id: i64,
    new: &NewFinding,
) -> Result<Option<Finding>> {
    validate_finding(new)?;
    let changed = conn
        .execute(
            "UPDATE audit_findings
                SET day = ?1, check_id = ?2, title = ?3, evidence = ?4, steps = ?5,
                    expect = ?6, result = NULL, error = NULL
              WHERE id = ?7 AND status = 'open'",
            params![
                new.day,
                new.check,
                new.title,
                serde_json::to_string(&new.evidence)?,
                serde_json::to_string(&new.steps)?,
                serde_json::to_string(&new.expect)?,
                finding_id,
            ],
        )
        .context("update_finding")?;
    let found = get_finding(conn, finding_id)?;
    if changed == 0 && found.is_some() {
        bail!("{REASON_NOT_OPEN}");
    }
    Ok(found)
}

pub fn record_outcome(
    conn: &Connection,
    finding_id: i64,
    status: FindingStatus,
    result: Option<&ApplyResult>,
    error: Option<&str>,
) -> Result<()> {
    let result_json = result.map(serde_json::to_string).transpose()?;
    conn.execute(
        "UPDATE audit_findings SET status = ?1, result = ?2, error = ?3 WHERE id = ?4",
        params![status_text(status), result_json, error, finding_id],
    )
    .context("record_outcome")?;
    Ok(())
}

#[path = "audit_store_test.rs"]
#[cfg(test)]
mod tests;
