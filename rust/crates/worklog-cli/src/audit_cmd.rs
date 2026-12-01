//! `worklog audit` — store an audit the assistant wrote, list past ones,
//! and read one back with its notes and status (spec 029, FR-12).

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Subcommand;
use serde_json::{to_value, Value};
use worklog_core::audit_contract::{Audit, AuditListItem, Finding, NewAudit, NewFinding};
use worklog_core::http;

use crate::daemon_client as daemon;
use crate::style;
use crate::ticket_cmd::dump;

#[derive(Subcommand, Debug)]
pub enum AuditCmd {
    /// Store an audit from a JSON file; prints its id.
    Create {
        #[arg(long)]
        file: PathBuf,
    },
    /// Replace an open finding from a JSON file holding one finding.
    Update {
        #[arg(long)]
        finding: i64,
        #[arg(long)]
        file: PathBuf,
    },
    /// Past audits, newest first.
    List,
    /// One audit with its findings; defaults to the latest.
    Show {
        id: Option<i64>,
        /// Only findings the Owner wrote a note on.
        #[arg(long)]
        notes: bool,
    },
}

pub fn run_audit<W: Write>(sub: AuditCmd, out: &mut W, json: bool) -> Result<()> {
    match sub {
        AuditCmd::Create { file } => {
            let new = read_new_audit(&file)?;
            let a: Audit = daemon::post("/audit/runs", &to_value(&new)?)?;
            if json {
                return dump(out, &a);
            }
            Ok(style::ok(
                out,
                &format!("Stored audit {} ({} findings)", a.id, a.findings.len()),
            )?)
        }
        AuditCmd::Update { finding, file } => {
            let new = read_new_finding(&file)?;
            let f: Finding = put_finding(finding, &to_value(&new)?)?;
            if json {
                return dump(out, &f);
            }
            Ok(style::ok(out, &format!("Updated finding {}", f.id))?)
        }
        AuditCmd::List => {
            let items: Vec<AuditListItem> = daemon::get("/audit/runs")?;
            if json {
                return dump(out, &items);
            }
            render_list(out, &items)
        }
        AuditCmd::Show { id, notes } => {
            let id = match id {
                Some(id) => id,
                None => {
                    let items: Vec<AuditListItem> = daemon::get("/audit/runs")?;
                    match items.first() {
                        Some(latest) => latest.id,
                        None => return Ok(writeln!(out, "No audits yet.")?),
                    }
                }
            };
            let mut a: Audit = daemon::get(&format!("/audit/runs/{id}"))?;
            if notes {
                a.findings.retain(|f| f.note.is_some());
            }
            if json {
                return dump(out, &a);
            }
            render_audit(out, &a, notes)
        }
    }
}

fn read_new_audit(file: &Path) -> Result<NewAudit> {
    let text =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    serde_json::from_str(&text).with_context(|| format!("{} is not a valid audit", file.display()))
}

fn read_new_finding(file: &Path) -> Result<NewFinding> {
    let text =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    serde_json::from_str(&text)
        .with_context(|| format!("{} is not a valid finding", file.display()))
}

fn put_finding(id: i64, body: &Value) -> Result<Finding> {
    let path = format!("/audit/findings/{id}");
    let resp = http::client()?
        .put(format!("{}{path}", daemon::BASE))
        .json(body)
        .send()
        .with_context(|| format!("PUT {path} — is the worklog daemon running?"))?;
    let status = resp.status();
    let text = resp.text().context("reading daemon response body")?;
    if !status.is_success() {
        let message = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v.get("error").and_then(Value::as_str).map(String::from));
        anyhow::bail!(message.unwrap_or_else(|| format!("daemon returned HTTP {status}: {text}")));
    }
    serde_json::from_str(&text).context("decoding daemon JSON response")
}

fn render_list<W: Write>(out: &mut W, items: &[AuditListItem]) -> Result<()> {
    if items.is_empty() {
        return Ok(writeln!(out, "No audits yet.")?);
    }
    for i in items {
        writeln!(
            out,
            "{}  {}..{}  {} findings, {} open, {} noted  ({})",
            i.id, i.period.start, i.period.end, i.findings, i.open, i.noted, i.created_at
        )?;
    }
    Ok(())
}

fn render_audit<W: Write>(out: &mut W, a: &Audit, notes_only: bool) -> Result<()> {
    writeln!(out, "Audit {}  {}..{}", a.id, a.period.start, a.period.end)?;
    if a.findings.is_empty() {
        let none = if notes_only {
            "No notes on this audit."
        } else {
            "No findings."
        };
        return Ok(writeln!(out, "{none}")?);
    }
    for f in &a.findings {
        let status = serde_json::to_value(f.status)?;
        writeln!(
            out,
            "\n[{}] {} {} — {} ({})",
            f.id,
            f.day,
            f.check,
            f.title,
            status.as_str().unwrap_or_default()
        )?;
        if let Some(note) = &f.note {
            writeln!(out, "  note: {note}")?;
        }
        if let Some(err) = &f.error {
            writeln!(out, "  error: {err}")?;
        }
        if !notes_only {
            for e in &f.evidence {
                writeln!(out, "  - {e}")?;
            }
            for (i, s) in f.steps.iter().enumerate() {
                writeln!(out, "  step {i}: {}", serde_json::to_string(s)?)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use clap::Parser;
    use worklog_core::audit_contract::{
        AuditPeriod, BlockRef, Finding, FindingStatus, PeriodKind, Step,
    };

    fn finding(id: i64, note: Option<&str>) -> Finding {
        Finding {
            id,
            audit_id: 7,
            day: "2026-11-20".into(),
            check: CHECK.into(),
            title: format!("title {id}"),
            evidence: vec!["Claude session 11:23–12:49".into()],
            steps: vec![],
            expect: vec![],
            note: note.map(String::from),
            status: FindingStatus::Open,
            result: None,
            error: None,
        }
    }
    const CHECK: &str = worklog_core::audit_contract::CHECK_IDS[0];

    fn audit(findings: Vec<Finding>) -> Audit {
        Audit {
            id: 7,
            created_at: "2026-11-24T10:00:00Z".into(),
            period: AuditPeriod {
                kind: PeriodKind::Day,
                start: "2026-11-20".into(),
                end: "2026-11-20".into(),
            },
            summary: vec![],
            findings,
        }
    }

    fn text<F: FnOnce(&mut Vec<u8>) -> Result<()>>(f: F) -> String {
        let mut buf = Vec::new();
        f(&mut buf).unwrap();
        String::from_utf8(buf).unwrap()
    }

    #[test]
    fn verbs_parse() {
        // catches: a verb or flag missing from the Cmd enum
        for args in [
            &["audit", "create", "--file", "a.json"][..],
            &["audit", "update", "--finding", "3", "--file", "f.json"],
            &["audit", "list"],
            &["audit", "show"],
            &["audit", "show", "7"],
            &["audit", "show", "7", "--notes"],
        ] {
            let mut argv = vec!["worklog"];
            argv.extend(args);
            Cli::try_parse_from(&argv).unwrap_or_else(|e| panic!("{args:?}: {e}"));
        }
        // catches: --file made optional
        assert!(Cli::try_parse_from(["worklog", "audit", "create"]).is_err());
        // catches: --finding or --file optional on update, finding id parsed as free text
        assert!(Cli::try_parse_from(["worklog", "audit", "update", "--file", "f.json"]).is_err());
        assert!(Cli::try_parse_from(["worklog", "audit", "update", "--finding", "3"]).is_err());
        assert!(Cli::try_parse_from([
            "worklog",
            "audit",
            "update",
            "--finding",
            "x",
            "--file",
            "f.json"
        ])
        .is_err());
        // catches: id parsed as free text
        assert!(Cli::try_parse_from(["worklog", "audit", "show", "abc"]).is_err());
    }

    #[test]
    fn notes_view_shows_only_noted_findings_with_text() {
        // catches: --notes ignored (shows every finding) and notes dropped from output
        let mut a = audit(vec![
            finding(1, None),
            finding(2, Some("put it on GENAI-2247")),
        ]);
        a.findings.retain(|f| f.note.is_some());
        let s = text(|o| render_audit(o, &a, true));
        assert!(s.contains("note: put it on GENAI-2247"), "{s}");
        assert!(s.contains("[2]") && !s.contains("[1]"), "{s}");
        assert!(
            !s.contains("Claude session"),
            "evidence hidden in notes view: {s}"
        );
    }

    #[test]
    fn full_view_shows_status_evidence_and_steps_and_empty_notes_message() {
        // catches: status chip/evidence omitted; empty notes view silent
        let mut f = finding(3, None);
        f.status = FindingStatus::Stale;
        f.steps = vec![Step::Duration {
            block: BlockRef::Id { id: 9 },
            minutes: 25,
        }];
        let s = text(|o| render_audit(o, &audit(vec![f]), false));
        assert!(s.contains("(stale)") && s.contains("Claude session"), "{s}");
        assert!(s.contains("step 0:") && s.contains("\"minutes\":25"), "{s}");
        let e = text(|o| render_audit(o, &audit(vec![]), true));
        assert!(e.contains("No notes on this audit."), "{e}");
    }

    #[test]
    fn list_shows_counts_and_empty_message() {
        // catches: counts swapped/dropped; empty list prints nothing
        assert_eq!(text(|o| render_list(o, &[])), "No audits yet.\n");
        let item = AuditListItem {
            id: 7,
            created_at: "2026-11-24T10:00:00Z".into(),
            period: audit(vec![]).period,
            findings: 12,
            open: 9,
            noted: 2,
        };
        let s = text(|o| render_list(o, &[item]));
        assert!(s.contains("12 findings, 9 open, 2 noted"), "{s}");
    }

    #[test]
    fn create_rejects_missing_and_malformed_files() {
        // catches: errors swallowed into an empty audit
        let dir = std::env::temp_dir().join(format!("audit_cmd_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(read_new_audit(&dir.join("missing.json")).is_err());
        let bad = dir.join("bad.json");
        std::fs::write(&bad, r#"{"period":{}}"#).unwrap();
        let err = read_new_audit(&bad).unwrap_err().to_string();
        assert!(err.contains("not a valid audit"), "{err}");
        let good = dir.join("good.json");
        std::fs::write(
            &good,
            r#"{"period":{"kind":"day","start":"2026-11-20","end":"2026-11-20"},"summary":[],"findings":[]}"#,
        )
        .unwrap();
        assert_eq!(read_new_audit(&good).unwrap().findings.len(), 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn update_file_rejects_missing_and_malformed_and_reads_a_finding() {
        // catches: errors swallowed; an audit file accepted as a finding
        let dir = std::env::temp_dir().join(format!("audit_upd_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(read_new_finding(&dir.join("missing.json")).is_err());
        let bad = dir.join("bad.json");
        std::fs::write(&bad, r#"{"period":{}}"#).unwrap();
        let err = read_new_finding(&bad).unwrap_err().to_string();
        assert!(err.contains("not a valid finding"), "{err}");
        let good = dir.join("good.json");
        std::fs::write(
            &good,
            r#"{"day":"2026-11-20","check":"short_text","title":"Texti","evidence":[],"steps":[],"expect":[]}"#,
        )
        .unwrap();
        assert_eq!(read_new_finding(&good).unwrap().title, "Texti");
        std::fs::remove_dir_all(&dir).ok();
    }
}
