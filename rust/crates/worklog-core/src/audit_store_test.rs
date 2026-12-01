//! Tests for T002 — audit tables and store (spec 029, FR-02, FR-03, FR-05, FR-20).

use super::*;
use crate::audit_contract::{BlockFingerprint, DaySummary};
use crate::db;

fn finding(day: &str, check: &str, steps: Vec<Step>) -> NewFinding {
    NewFinding {
        day: day.to_string(),
        check: check.to_string(),
        title: "Röng færsla á GENAI-2247".to_string(),
        evidence: vec!["Claude session 11:23–12:49 þjónusta: SharePoint lagfæring".to_string()],
        steps,
        expect: vec![BlockFingerprint {
            block_id: 7,
            started_at: "2026-11-02T09:00:00Z".to_string(),
            ended_at: "2026-11-02T10:00:00Z".to_string(),
            jira_issue: Some("GENAI-1".to_string()),
        }],
    }
}

fn audit_with(findings: Vec<NewFinding>) -> NewAudit {
    NewAudit {
        period: AuditPeriod {
            kind: PeriodKind::Week,
            start: "2026-11-02".to_string(),
            end: "2026-11-08".to_string(),
        },
        summary: vec![DaySummary {
            day: "2026-11-02".to_string(),
            work_seconds: 28800,
            tempo_seconds: 27000,
            billable_seconds: 19800,
        }],
        findings,
    }
}

fn block(id: i64) -> BlockRef {
    BlockRef::Id { id }
}

fn split(block: BlockRef) -> Step {
    Step::Split {
        block,
        first_minutes: 30,
    }
}

fn describe(block: BlockRef) -> Step {
    Step::Describe {
        block,
        description: "x".to_string(),
    }
}

fn create_ticket() -> Step {
    Step::CreateTicket {
        summary: "s".to_string(),
        description: "d".to_string(),
        account_id: "a".to_string(),
    }
}

fn one_finding(steps: Vec<Step>) -> NewAudit {
    audit_with(vec![finding("2026-11-02", "wrong_ticket", steps)])
}

#[test]
fn created_audit_reads_back_as_given_with_icelandic_text() {
    let conn = db::open_memory().unwrap();
    let new = one_finding(vec![
        split(block(7)),
        describe(BlockRef::SplitTail { step: 0 }),
    ]);
    let created = create_audit(&conn, &new).unwrap();
    let read = get_audit(&conn, created.id).unwrap().unwrap();
    assert_eq!(read, created);
    assert_eq!(read.period, new.period);
    assert_eq!(read.summary, new.summary);
    let stored = &read.findings[0];
    assert_eq!(stored.title, "Röng færsla á GENAI-2247");
    assert_eq!(stored.evidence, new.findings[0].evidence);
    assert_eq!(stored.steps, new.findings[0].steps);
    assert_eq!(stored.expect, new.findings[0].expect);
    assert_eq!(stored.status, FindingStatus::Open);
    assert_eq!(stored.note, None);
    assert_eq!(stored.audit_id, created.id);
}

#[test]
fn missing_audit_is_none() {
    let conn = db::open_memory().unwrap();
    assert_eq!(get_audit(&conn, 999).unwrap(), None);
}

#[test]
fn unknown_check_is_rejected_and_nothing_is_stored() {
    let conn = db::open_memory().unwrap();
    // a valid first finding must not survive a bad second one (no partial write)
    let new = audit_with(vec![
        finding("2026-11-02", "wrong_ticket", vec![]),
        finding("2026-11-03", "review", vec![]),
    ]);
    assert!(create_audit(&conn, &new).is_err());
    assert!(list_audits(&conn).unwrap().is_empty());
}

#[test]
fn every_check_id_is_accepted_and_a_prefix_is_not() {
    let conn = db::open_memory().unwrap();
    for check in CHECK_IDS {
        create_audit(
            &conn,
            &audit_with(vec![finding("2026-11-02", check, vec![])]),
        )
        .unwrap();
    }
    // catches starts_with matching
    let prefixed = audit_with(vec![finding("2026-11-02", "wrong_ticket_extra", vec![])]);
    assert!(create_audit(&conn, &prefixed).is_err());
    let empty = audit_with(vec![finding("2026-11-02", "", vec![])]);
    assert!(create_audit(&conn, &empty).is_err());
}

#[test]
fn split_reference_must_point_to_an_earlier_split() {
    let conn = db::open_memory().unwrap();
    let ok = |steps| create_audit(&conn, &one_finding(steps)).is_ok();
    assert!(ok(vec![
        split(block(1)),
        describe(BlockRef::SplitHead { step: 0 })
    ]));
    assert!(ok(vec![
        split(block(1)),
        describe(BlockRef::SplitTail { step: 0 })
    ]));
    // to itself: catches `<=` instead of `<`
    assert!(!ok(vec![
        split(block(1)),
        split(BlockRef::SplitTail { step: 1 })
    ]));
    // forward: catches a bounds-only check
    assert!(!ok(vec![
        describe(BlockRef::SplitHead { step: 1 }),
        split(block(1)),
    ]));
    // earlier but not a split: catches a check that only compares indexes
    assert!(!ok(vec![
        describe(block(1)),
        describe(BlockRef::SplitTail { step: 0 })
    ]));
    // out of range: catches an unguarded index (panic)
    assert!(!ok(vec![describe(BlockRef::SplitHead { step: 9 })]));
}

#[test]
fn created_reference_must_point_to_an_earlier_create_ticket() {
    let conn = db::open_memory().unwrap();
    let ok = |steps| create_audit(&conn, &one_finding(steps)).is_ok();
    let pin = |step| Step::PinHours {
        day: "2026-11-02".to_string(),
        ticket: TicketRef::Created { step },
        seconds: Some(1800),
    };
    let assign = |step| Step::Assign {
        block: block(1),
        ticket: Some(TicketRef::Created { step }),
    };
    assert!(ok(vec![create_ticket(), assign(0)]));
    assert!(ok(vec![create_ticket(), pin(0)]));
    assert!(!ok(vec![assign(0)]));
    assert!(!ok(vec![create_ticket(), assign(1)]));
    assert!(!ok(vec![assign(1), create_ticket()]));
    // a split is not a created ticket (kind mismatch)
    assert!(!ok(vec![split(block(1)), pin(0)]));
    assert!(!ok(vec![pin(5)]));
    // a ticket key and an unset ticket need no earlier step
    assert!(ok(vec![Step::Assign {
        block: block(1),
        ticket: Some(TicketRef::Key {
            key: "GENAI-2205".to_string()
        }),
    }]));
    assert!(ok(vec![Step::Assign {
        block: block(1),
        ticket: None
    }]));
}

#[test]
fn a_reference_is_checked_in_each_step_kind_that_carries_one() {
    let conn = db::open_memory().unwrap();
    let bad = BlockRef::SplitHead { step: 0 };
    for step in [
        Step::Duration {
            block: bad.clone(),
            minutes: 30,
        },
        Step::Personal {
            block: bad.clone(),
            is_personal: true,
        },
        Step::Assign {
            block: bad.clone(),
            ticket: None,
        },
        split(bad.clone()),
    ] {
        assert!(create_audit(&conn, &one_finding(vec![step])).is_err());
    }
}

#[test]
fn findings_are_ordered_by_day_then_id() {
    let conn = db::open_memory().unwrap();
    let new = audit_with(vec![
        finding("2026-11-03", "wrong_ticket", vec![]),
        finding("2026-11-02", "short_text", vec![]),
        finding("2026-11-02", "odd_hours", vec![]),
    ]);
    let audit = create_audit(&conn, &new).unwrap();
    let order: Vec<(&str, &str)> = audit
        .findings
        .iter()
        .map(|f| (f.day.as_str(), f.check.as_str()))
        .collect();
    assert_eq!(
        order,
        [
            ("2026-11-02", "short_text"),
            ("2026-11-02", "odd_hours"),
            ("2026-11-03", "wrong_ticket")
        ]
    );
}

#[test]
fn note_round_trips_blank_clears_and_icelandic_is_kept() {
    let conn = db::open_memory().unwrap();
    let audit = create_audit(
        &conn,
        &audit_with(vec![
            finding("2026-11-02", "wrong_ticket", vec![]),
            finding("2026-11-02", "short_text", vec![]),
        ]),
    )
    .unwrap();
    let (first, second) = (audit.findings[0].id, audit.findings[1].id);
    let text = "Settu á GENAI-2247, þetta er ekki ætlað öðrum – ð æ";
    let saved = set_note(&conn, first, Some(text)).unwrap().unwrap();
    assert_eq!(saved.note.as_deref(), Some(text));
    let read = get_audit(&conn, audit.id).unwrap().unwrap();
    assert_eq!(read.findings[0].note.as_deref(), Some(text));
    // sibling untouched: catches an UPDATE without the id filter
    assert_eq!(read.findings[1].note, None);
    // blank clears to NULL: catches storing "" or "   "
    for blank in [Some(""), Some("  \n\t "), None] {
        set_note(&conn, first, Some("x")).unwrap();
        let cleared = set_note(&conn, first, blank).unwrap().unwrap();
        assert_eq!(cleared.note, None, "blank {blank:?}");
    }
    assert_eq!(
        set_note(&conn, second, Some("  ")).unwrap().unwrap().note,
        None
    );
    // missing finding
    assert_eq!(set_note(&conn, 99999, Some("x")).unwrap(), None);
}

#[test]
fn list_is_newest_first_with_counts() {
    let conn = db::open_memory().unwrap();
    let older = create_audit(
        &conn,
        &audit_with(vec![finding("2026-11-02", "short_text", vec![])]),
    )
    .unwrap();
    let newer = create_audit(
        &conn,
        &audit_with(vec![
            finding("2026-11-02", "wrong_ticket", vec![]),
            finding("2026-11-03", "odd_hours", vec![]),
            finding("2026-11-04", "day_not_8h", vec![]),
        ]),
    )
    .unwrap();
    let empty = create_audit(&conn, &audit_with(vec![])).unwrap();
    set_note(&conn, newer.findings[0].id, Some("note")).unwrap();
    record_outcome(
        &conn,
        newer.findings[1].id,
        FindingStatus::Applied,
        None,
        None,
    )
    .unwrap();

    let list = list_audits(&conn).unwrap();
    let ids: Vec<i64> = list.iter().map(|a| a.id).collect();
    assert_eq!(ids, [empty.id, newer.id, older.id]);
    assert_eq!((list[0].findings, list[0].open, list[0].noted), (0, 0, 0));
    // 3 findings, 2 still open (one applied), 1 noted
    assert_eq!((list[1].findings, list[1].open, list[1].noted), (3, 2, 1));
    assert_eq!((list[2].findings, list[2].open, list[2].noted), (1, 1, 0));
    assert_eq!(list[1].period, newer.period);
}

#[test]
fn outcome_is_recorded_and_read_back() {
    let conn = db::open_memory().unwrap();
    let audit = create_audit(
        &conn,
        &audit_with(vec![
            finding("2026-11-02", "wrong_ticket", vec![]),
            finding("2026-11-02", "short_text", vec![]),
        ]),
    )
    .unwrap();
    let (first, second) = (audit.findings[0].id, audit.findings[1].id);
    let result = ApplyResult {
        done: vec!["block 42183 → GENAI-2205".to_string()],
        created_keys: vec!["GENAI-2300".to_string()],
        new_block_ids: vec![11, 12],
    };
    record_outcome(&conn, first, FindingStatus::Applied, Some(&result), None).unwrap();
    record_outcome(
        &conn,
        second,
        FindingStatus::Failed,
        None,
        Some("Ekki hægt: þetta breyttist"),
    )
    .unwrap();
    let read = get_audit(&conn, audit.id).unwrap().unwrap();
    assert_eq!(read.findings[0].status, FindingStatus::Applied);
    assert_eq!(read.findings[0].result, Some(result));
    assert_eq!(read.findings[0].error, None);
    assert_eq!(read.findings[1].status, FindingStatus::Failed);
    assert_eq!(read.findings[1].result, None);
    assert_eq!(
        read.findings[1].error.as_deref(),
        Some("Ekki hægt: þetta breyttist")
    );
    // a later outcome replaces the earlier one
    record_outcome(
        &conn,
        second,
        FindingStatus::Stale,
        None,
        Some("changed since audit, ask in chat"),
    )
    .unwrap();
    let again = get_audit(&conn, audit.id).unwrap().unwrap();
    assert_eq!(again.findings[1].status, FindingStatus::Stale);
}

#[test]
fn line_text_created_reference_must_point_to_an_earlier_create_ticket() {
    let conn = db::open_memory().unwrap();
    let ok = |steps| create_audit(&conn, &one_finding(steps)).is_ok();
    let text = |ticket| Step::LineText {
        day: "2026-11-02".to_string(),
        ticket,
        was: None,
        text: "Leiðrétt".to_string(),
    };
    let created = |step| TicketRef::Created { step };
    assert!(ok(vec![create_ticket(), text(created(0))]));
    // catches: line_text left out of the reference check
    assert!(!ok(vec![text(created(0))]));
    // catches: `>` instead of `>=` (a step pointing at itself)
    assert!(!ok(vec![create_ticket(), text(created(1))]));
    // catches: kind not checked (a split is not a created ticket)
    assert!(!ok(vec![split(block(1)), text(created(0))]));
    assert!(ok(vec![text(TicketRef::Key {
        key: "GENAI-2248".to_string()
    })]));
}

fn replacement() -> NewFinding {
    let mut f = finding("2026-11-03", "short_text", vec![describe(block(7))]);
    f.title = "Lagfærður texti: þjónusta".to_string();
    f.evidence = vec!["Ný sönnun".to_string()];
    f.expect = vec![];
    f
}

#[test]
fn update_replaces_an_open_finding_in_place_keeps_note_and_siblings() {
    let conn = db::open_memory().unwrap();
    let audit = create_audit(
        &conn,
        &audit_with(vec![
            finding("2026-11-02", "wrong_ticket", vec![]),
            finding("2026-11-02", "day_not_8h", vec![]),
        ]),
    )
    .unwrap();
    let (first, second) = (audit.findings[0].id, audit.findings[1].id);
    set_note(&conn, first, Some("athugasemd")).unwrap();
    record_outcome(&conn, first, FindingStatus::Open, None, Some("old error")).unwrap();
    let new = replacement();
    let got = update_finding(&conn, first, &new).unwrap().unwrap();
    // catches: a new row instead of in place (id changes), fields not replaced
    assert_eq!(got.id, first);
    assert_eq!(got.audit_id, audit.id);
    assert_eq!(got.day, new.day);
    assert_eq!(got.check, new.check);
    assert_eq!(got.title, "Lagfærður texti: þjónusta");
    assert_eq!(got.evidence, new.evidence);
    assert_eq!(got.steps, new.steps);
    assert_eq!(got.expect, new.expect);
    // catches: note wiped by the update
    assert_eq!(got.note.as_deref(), Some("athugasemd"));
    // catches: stale error/result left behind
    assert_eq!(
        (got.status, got.result, got.error),
        (FindingStatus::Open, None, None)
    );
    // catches: UPDATE without WHERE id (siblings overwritten) or a duplicate row
    let read = get_audit(&conn, audit.id).unwrap().unwrap();
    assert_eq!(read.findings.len(), 2);
    let sibling = read.findings.iter().find(|f| f.id == second).unwrap();
    assert_eq!(sibling.check, "day_not_8h");
    assert_eq!(sibling.title, audit.findings[1].title);
}

#[test]
fn update_refuses_every_status_but_open_and_changes_nothing() {
    // catches: status check missing, or only checking one non-open status
    for status in [
        FindingStatus::Applied,
        FindingStatus::Failed,
        FindingStatus::Stale,
    ] {
        let conn = db::open_memory().unwrap();
        let audit = create_audit(&conn, &one_finding(vec![])).unwrap();
        let id = audit.findings[0].id;
        record_outcome(&conn, id, status, None, None).unwrap();
        let err = update_finding(&conn, id, &replacement()).unwrap_err();
        assert_eq!(err.to_string(), crate::audit_contract::REASON_NOT_OPEN);
        let read = get_finding(&conn, id).unwrap().unwrap();
        assert_eq!(read.title, audit.findings[0].title, "{status:?}");
        assert_eq!(read.status, status);
    }
}

#[test]
fn update_unknown_id_is_none_and_creates_nothing() {
    // catches: Err or an insert for a missing id
    let conn = db::open_memory().unwrap();
    assert_eq!(update_finding(&conn, 99999, &replacement()).unwrap(), None);
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM audit_findings", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn update_validates_like_create_and_leaves_the_finding_untouched() {
    let conn = db::open_memory().unwrap();
    let audit = create_audit(&conn, &one_finding(vec![])).unwrap();
    let id = audit.findings[0].id;
    // catches: unknown check accepted on update
    let mut bad_check = replacement();
    bad_check.check = "nope".to_string();
    assert!(update_finding(&conn, id, &bad_check).is_err());
    // catches: a forward / wrong-kind step reference accepted on update
    let mut bad_ref = replacement();
    bad_ref.steps = vec![describe(BlockRef::SplitHead { step: 0 })];
    assert!(update_finding(&conn, id, &bad_ref).is_err());
    let read = get_finding(&conn, id).unwrap().unwrap();
    assert_eq!(read.title, audit.findings[0].title);
    assert_eq!(read.check, "wrong_ticket");
}
