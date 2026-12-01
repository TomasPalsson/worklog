//! Tests for T006 — apply engine (spec 029, FR-01, FR-08..FR-11, FR-17).

use super::*;
use crate::audit_contract::{BlockFingerprint, BlockRef, Step, TicketRef};
use crate::db;
use crate::tempo_line_contract::TempoLineKey;
use rusqlite::params;

const DAY: &str = "2026-11-02";

fn seed_block(conn: &Connection, issue: Option<&str>, start: &str, end: &str, secs: i64) -> i64 {
    conn.execute(
        "INSERT INTO blocks (day, jira_issue, started_at, ended_at, duration_seconds)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![DAY, issue, start, end, secs],
    )
    .unwrap();
    conn.last_insert_rowid()
}

fn hour_block(conn: &Connection, issue: Option<&str>) -> i64 {
    seed_block(
        conn,
        issue,
        "2026-11-02T09:00:00+00:00",
        "2026-11-02T10:00:00+00:00",
        3600,
    )
}

fn fingerprint(conn: &Connection, id: i64) -> BlockFingerprint {
    let b = crate::repo::get_block(conn, id).unwrap().unwrap();
    BlockFingerprint {
        block_id: id,
        started_at: b.started_at,
        ended_at: b.ended_at,
        jira_issue: b.jira_issue,
    }
}

fn by_id(id: i64) -> BlockRef {
    BlockRef::Id { id }
}

fn key(k: &str) -> TicketRef {
    TicketRef::Key { key: k.to_string() }
}

fn run(conn: &Connection, ctx: &mut ApplyCtx, i: usize, s: &Step) -> Result<()> {
    run_step(conn, ctx, i, s, &[])
}

fn issue_of(conn: &Connection, id: i64) -> Option<String> {
    crate::repo::get_block(conn, id)
        .unwrap()
        .unwrap()
        .jira_issue
}

// ---- is_stale ----

#[test]
fn matching_fingerprints_are_fresh() {
    let conn = db::open_memory().unwrap();
    let id = hour_block(&conn, Some("GENAI-1"));
    assert!(!is_stale(&conn, &[fingerprint(&conn, id)]).unwrap());
}

#[test]
fn empty_expect_is_fresh() {
    // catches: treating "nothing to compare" as stale
    let conn = db::open_memory().unwrap();
    assert!(!is_stale(&conn, &[]).unwrap());
}

#[test]
fn missing_block_is_stale() {
    // catches: skipping blocks that no longer exist
    let conn = db::open_memory().unwrap();
    let mut fp = fingerprint(&conn, hour_block(&conn, None));
    fp.block_id += 100;
    assert!(is_stale(&conn, &[fp]).unwrap());
}

#[test]
fn changed_start_is_stale() {
    // catches: comparing only the ticket
    let conn = db::open_memory().unwrap();
    let mut fp = fingerprint(&conn, hour_block(&conn, Some("GENAI-1")));
    fp.started_at = "2026-11-02T09:30:00+00:00".to_string();
    assert!(is_stale(&conn, &[fp]).unwrap());
}

#[test]
fn changed_end_is_stale() {
    // catches: comparing only the start
    let conn = db::open_memory().unwrap();
    let mut fp = fingerprint(&conn, hour_block(&conn, Some("GENAI-1")));
    fp.ended_at = "2026-11-02T10:30:00+00:00".to_string();
    assert!(is_stale(&conn, &[fp]).unwrap());
}

#[test]
fn changed_ticket_is_stale() {
    let conn = db::open_memory().unwrap();
    let mut fp = fingerprint(&conn, hour_block(&conn, Some("GENAI-1")));
    fp.jira_issue = Some("GENAI-2".to_string());
    assert!(is_stale(&conn, &[fp]).unwrap());
}

#[test]
fn cleared_ticket_is_stale() {
    // catches: treating None as a wildcard
    let conn = db::open_memory().unwrap();
    let mut fp = fingerprint(&conn, hour_block(&conn, Some("GENAI-1")));
    fp.jira_issue = None;
    assert!(is_stale(&conn, &[fp]).unwrap());
}

#[test]
fn only_the_second_fingerprint_differs() {
    // catches: checking only the first entry
    let conn = db::open_memory().unwrap();
    let a = hour_block(&conn, Some("GENAI-1"));
    let b = hour_block(&conn, Some("GENAI-2"));
    let mut second = fingerprint(&conn, b);
    second.jira_issue = Some("GENAI-9".to_string());
    assert!(is_stale(&conn, &[fingerprint(&conn, a), second]).unwrap());
}

// ---- scale_pins ----

fn current(pairs: &[(&str, i64)]) -> Vec<(String, i64)> {
    pairs.iter().map(|(k, s)| (k.to_string(), *s)).collect()
}

fn ticked(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

#[test]
fn scale_weights_by_current_and_gives_leftover_to_largest() {
    // 6h on the day, target 8h: extra 7200. A 14400 : B 7200 -> floor shares 3600 / 1800,
    // leftover 1800 to A. Pins are new totals. Catches: delta instead of total,
    // leftover to the smallest, no flooring to 1800.
    let pins = scale_pins(
        &current(&[("A", 14400), ("B", 7200)]),
        &ticked(&["A", "B"]),
        28800,
    )
    .unwrap();
    assert_eq!(
        pins,
        vec![("A".to_string(), 19800), ("B".to_string(), 9000)]
    );
}

#[test]
fn scale_ignores_unticked_weights_but_counts_their_hours() {
    // extra = 28800 - (14400+7200+3600) = 3600; only A ticked -> A gets all of it.
    // catches: extra computed from ticked tickets only.
    let pins = scale_pins(
        &current(&[("A", 14400), ("B", 7200), ("C", 3600)]),
        &ticked(&["A"]),
        28800,
    )
    .unwrap();
    assert_eq!(pins, vec![("A".to_string(), 18000)]);
}

#[test]
fn scale_all_zero_weights_split_equally_with_leftover_to_first() {
    // extra 28800 / 3 = 9600 -> 9000 each, leftover 1800 to the first.
    // catches: divide by zero, dropping the leftover.
    let pins = scale_pins(&[], &ticked(&["A", "B", "C"]), 28800).unwrap();
    assert_eq!(
        pins,
        vec![
            ("A".to_string(), 10800),
            ("B".to_string(), 9000),
            ("C".to_string(), 9000)
        ]
    );
}

#[test]
fn scale_never_pins_below_one_half_hour() {
    // extra 1800, weights 27000 : 0 -> B's share is 0 and B has nothing; no 0 pin.
    // catches: returning a pin of 0 (which set_hours rejects).
    let pins = scale_pins(&current(&[("A", 27000)]), &ticked(&["A", "B"]), 28800).unwrap();
    assert_eq!(pins, vec![("A".to_string(), 28800)]);
}

#[test]
fn scale_total_is_exactly_the_target() {
    let cur = current(&[("A", 5400), ("B", 3600), ("C", 1800)]);
    let pins = scale_pins(&cur, &ticked(&["A", "B", "C"]), 28800).unwrap();
    assert_eq!(pins.iter().map(|(_, s)| s).sum::<i64>(), 28800);
    assert!(pins.iter().all(|(_, s)| s % 1800 == 0 && *s >= 1800));
}

#[test]
fn scale_without_ticks_names_the_reason() {
    // catches: Ok(empty) or a different message
    let err = scale_pins(&current(&[("A", 3600)]), &[], 28800).unwrap_err();
    assert_eq!(err, REASON_NO_TICKETS);
}

#[test]
fn scale_day_exactly_full_is_refused() {
    // catches: extra < 0 instead of <= 0
    let err = scale_pins(&current(&[("A", 28800)]), &ticked(&["A"]), 28800).unwrap_err();
    assert_eq!(err, REASON_DAY_FULL);
}

#[test]
fn scale_day_over_full_is_refused() {
    let err = scale_pins(&current(&[("A", 30600)]), &ticked(&["A"]), 28800).unwrap_err();
    assert_eq!(err, REASON_DAY_FULL);
}

#[test]
fn scale_one_half_hour_short_is_accepted() {
    // just inside the limit
    let pins = scale_pins(&current(&[("A", 27000)]), &ticked(&["A"]), 28800).unwrap();
    assert_eq!(pins, vec![("A".to_string(), 28800)]);
}

// ---- run_step ----

#[test]
fn assign_sets_and_clears_the_ticket() {
    let conn = db::open_memory().unwrap();
    let id = hour_block(&conn, Some("GENAI-1"));
    let mut ctx = ApplyCtx::default();
    run(
        &conn,
        &mut ctx,
        0,
        &Step::Assign {
            block: by_id(id),
            ticket: Some(key("GENAI-2")),
        },
    )
    .unwrap();
    assert_eq!(issue_of(&conn, id).as_deref(), Some("GENAI-2"));
    run(
        &conn,
        &mut ctx,
        1,
        &Step::Assign {
            block: by_id(id),
            ticket: None,
        },
    )
    .unwrap();
    assert_eq!(issue_of(&conn, id), None);
    assert_eq!(ctx.result.done.len(), 2);
}

#[test]
fn split_records_the_tail_and_later_steps_reach_both_halves() {
    // catches: refs resolved to the original id for both halves
    let conn = db::open_memory().unwrap();
    let id = hour_block(&conn, Some("GENAI-1"));
    let mut ctx = ApplyCtx::default();
    run(
        &conn,
        &mut ctx,
        0,
        &Step::Split {
            block: by_id(id),
            first_minutes: 20,
        },
    )
    .unwrap();
    assert_eq!(ctx.result.new_block_ids.len(), 1);
    let tail = ctx.result.new_block_ids[0];
    assert_ne!(tail, id);
    run(
        &conn,
        &mut ctx,
        1,
        &Step::Assign {
            block: BlockRef::SplitTail { step: 0 },
            ticket: Some(key("GENAI-7")),
        },
    )
    .unwrap();
    run(
        &conn,
        &mut ctx,
        2,
        &Step::Describe {
            block: BlockRef::SplitHead { step: 0 },
            description: "Lagfæring á þjónustu".to_string(),
        },
    )
    .unwrap();
    assert_eq!(issue_of(&conn, tail).as_deref(), Some("GENAI-7"));
    assert_eq!(issue_of(&conn, id).as_deref(), Some("GENAI-1"));
    let head = crate::repo::get_block(&conn, id).unwrap().unwrap();
    assert_eq!(head.description.as_deref(), Some("Lagfæring á þjónustu"));
    assert_eq!(head.duration_seconds, 1200);
}

#[test]
fn split_ref_to_a_step_that_did_not_split_fails() {
    // catches: silently falling back to some block
    let conn = db::open_memory().unwrap();
    hour_block(&conn, None);
    let mut ctx = ApplyCtx::default();
    let r = run(
        &conn,
        &mut ctx,
        1,
        &Step::Assign {
            block: BlockRef::SplitTail { step: 0 },
            ticket: None,
        },
    );
    assert!(r.is_err());
}

#[test]
fn created_ticket_ref_uses_the_recorded_key() {
    let conn = db::open_memory().unwrap();
    let id = hour_block(&conn, None);
    let mut ctx = ApplyCtx::default();
    ctx.record_created(0, "GENAI-300".to_string());
    run(
        &conn,
        &mut ctx,
        1,
        &Step::Assign {
            block: by_id(id),
            ticket: Some(TicketRef::Created { step: 0 }),
        },
    )
    .unwrap();
    assert_eq!(issue_of(&conn, id).as_deref(), Some("GENAI-300"));
    assert_eq!(ctx.result.created_keys, vec!["GENAI-300".to_string()]);
}

#[test]
fn created_ref_without_a_created_ticket_fails_and_leaves_the_block() {
    let conn = db::open_memory().unwrap();
    let id = hour_block(&conn, Some("GENAI-1"));
    let mut ctx = ApplyCtx::default();
    let r = run(
        &conn,
        &mut ctx,
        1,
        &Step::Assign {
            block: by_id(id),
            ticket: Some(TicketRef::Created { step: 0 }),
        },
    );
    assert!(r.is_err());
    assert_eq!(issue_of(&conn, id).as_deref(), Some("GENAI-1"));
}

#[test]
fn duration_and_personal_apply() {
    let conn = db::open_memory().unwrap();
    let id = hour_block(&conn, None);
    let mut ctx = ApplyCtx::default();
    run(
        &conn,
        &mut ctx,
        0,
        &Step::Duration {
            block: by_id(id),
            minutes: 30,
        },
    )
    .unwrap();
    run(
        &conn,
        &mut ctx,
        1,
        &Step::Personal {
            block: by_id(id),
            is_personal: true,
        },
    )
    .unwrap();
    let b = crate::repo::get_block(&conn, id).unwrap().unwrap();
    assert_eq!(b.duration_seconds, 1800);
    assert!(b.is_personal);
}

#[test]
fn missing_block_fails() {
    let conn = db::open_memory().unwrap();
    let mut ctx = ApplyCtx::default();
    assert!(run(
        &conn,
        &mut ctx,
        0,
        &Step::Duration {
            block: by_id(999),
            minutes: 30
        }
    )
    .is_err());
    assert!(ctx.result.done.is_empty());
}

fn line_hours(conn: &Connection, issue: &str) -> Option<i64> {
    let key = TempoLineKey {
        day: DAY.to_string(),
        jira_issue: issue.to_string(),
    };
    crate::tempo_lines::line_for(conn, &key)
        .unwrap()
        .unwrap()
        .hours_override_seconds
}

#[test]
fn pin_hours_sets_and_clears() {
    let conn = db::open_memory().unwrap();
    hour_block(&conn, Some("GENAI-1"));
    let mut ctx = ApplyCtx::default();
    let pin = |seconds| Step::PinHours {
        day: DAY.to_string(),
        ticket: key("GENAI-1"),
        seconds,
    };
    run(&conn, &mut ctx, 0, &pin(Some(5400))).unwrap();
    assert_eq!(line_hours(&conn, "GENAI-1"), Some(5400));
    run(&conn, &mut ctx, 1, &pin(None)).unwrap();
    assert_eq!(line_hours(&conn, "GENAI-1"), None);
}

#[test]
fn pin_hours_rejects_off_grid_and_zero() {
    // catches: skipping the half-hour check (1799, 0)
    let conn = db::open_memory().unwrap();
    hour_block(&conn, Some("GENAI-1"));
    let mut ctx = ApplyCtx::default();
    for bad in [1799, 0, 2700] {
        let step = Step::PinHours {
            day: DAY.to_string(),
            ticket: key("GENAI-1"),
            seconds: Some(bad),
        };
        assert!(run(&conn, &mut ctx, 0, &step).is_err(), "{bad}");
    }
    assert_eq!(line_hours(&conn, "GENAI-1"), None);
}

fn seed_scale_day(conn: &Connection) {
    seed_block(
        conn,
        Some("GENAI-1"),
        "2026-11-02T08:00:00+00:00",
        "2026-11-02T12:00:00+00:00",
        14400,
    );
    seed_block(
        conn,
        Some("GENAI-2"),
        "2026-11-02T12:00:00+00:00",
        "2026-11-02T14:00:00+00:00",
        7200,
    );
}

fn scale_step(candidates: &[&str]) -> Step {
    Step::ScaleDay {
        day: DAY.to_string(),
        candidates: ticked(candidates),
    }
}

#[test]
fn scale_day_pins_the_ticked_tickets_to_eight_hours() {
    let conn = db::open_memory().unwrap();
    seed_scale_day(&conn);
    let mut ctx = ApplyCtx::default();
    run_step(
        &conn,
        &mut ctx,
        0,
        &scale_step(&["GENAI-1", "GENAI-2"]),
        &ticked(&["GENAI-1", "GENAI-2"]),
    )
    .unwrap();
    assert_eq!(line_hours(&conn, "GENAI-1"), Some(19800));
    assert_eq!(line_hours(&conn, "GENAI-2"), Some(9000));
    let total: i64 = crate::tempo_lines::lines_for_day(&conn, DAY)
        .unwrap()
        .iter()
        .map(|l| l.effective_seconds)
        .sum();
    assert_eq!(total, 28800);
}

#[test]
fn scale_day_without_ticks_fails_with_the_reason() {
    let conn = db::open_memory().unwrap();
    seed_scale_day(&conn);
    let mut ctx = ApplyCtx::default();
    let err = run_step(&conn, &mut ctx, 0, &scale_step(&["GENAI-1"]), &[]).unwrap_err();
    assert_eq!(err.to_string(), REASON_NO_TICKETS);
    assert_eq!(line_hours(&conn, "GENAI-1"), None);
}

#[test]
fn scale_day_full_fails_with_the_reason() {
    let conn = db::open_memory().unwrap();
    seed_block(
        &conn,
        Some("GENAI-1"),
        "2026-11-02T08:00:00+00:00",
        "2026-11-02T16:00:00+00:00",
        28800,
    );
    let mut ctx = ApplyCtx::default();
    let err = run_step(
        &conn,
        &mut ctx,
        0,
        &scale_step(&["GENAI-1"]),
        &ticked(&["GENAI-1"]),
    )
    .unwrap_err();
    assert_eq!(err.to_string(), REASON_DAY_FULL);
}

#[test]
fn scale_day_refuses_a_ticked_ticket_outside_the_candidates() {
    // catches: trusting scale_tickets from the request
    let conn = db::open_memory().unwrap();
    seed_scale_day(&conn);
    let mut ctx = ApplyCtx::default();
    let r = run_step(
        &conn,
        &mut ctx,
        0,
        &scale_step(&["GENAI-1"]),
        &ticked(&["GENAI-2"]),
    );
    assert!(r.is_err());
    assert_eq!(line_hours(&conn, "GENAI-2"), None);
}

#[test]
fn create_ticket_is_not_run_here() {
    // the daemon creates tickets; run_step must not pretend to
    let conn = db::open_memory().unwrap();
    let mut ctx = ApplyCtx::default();
    let step = Step::CreateTicket {
        summary: "s".to_string(),
        description: "d".to_string(),
        account_id: "a".to_string(),
    };
    assert!(run(&conn, &mut ctx, 0, &step).is_err());
}

#[test]
fn scale_counts_a_repeated_tick_once() {
    // catches: a duplicate doubling that ticket's weight and pin
    let pins = scale_pins(&current(&[("A", 14400)]), &ticked(&["A", "A"]), 28800).unwrap();
    assert_eq!(pins, vec![("A".to_string(), 28800)]);
}

#[test]
fn scale_pins_to_8h() {
    // extra = 28800 - 19800 = 9000; A:B = 2:1 -> 5400 / 1800, leftover 1800 to A.
    let pins = scale_pins(
        &current(&[("A", 7200), ("B", 3600), ("C", 9000)]),
        &ticked(&["A", "B"]),
        28800,
    )
    .unwrap();
    assert_eq!(
        pins,
        vec![("A".to_string(), 14400), ("B".to_string(), 5400)]
    );
}

#[test]
fn apply_keeps_tempo_id() {
    // catches: a step that clears or rewrites tempo_worklog_id (FR-01)
    let conn = db::open_memory().unwrap();
    let id = hour_block(&conn, Some("GENAI-1"));
    conn.execute(
        "UPDATE blocks SET tempo_worklog_id = 'T-123' WHERE id = ?1",
        params![id],
    )
    .unwrap();
    let mut ctx = ApplyCtx::default();
    let steps = [
        Step::Assign {
            block: by_id(id),
            ticket: Some(key("GENAI-2")),
        },
        Step::Duration {
            block: by_id(id),
            minutes: 50,
        },
        Step::Describe {
            block: by_id(id),
            description: "x".to_string(),
        },
        Step::Personal {
            block: by_id(id),
            is_personal: true,
        },
        Step::Split {
            block: by_id(id),
            first_minutes: 20,
        },
    ];
    for (i, step) in steps.iter().enumerate() {
        run(&conn, &mut ctx, i, step).unwrap();
        let b = crate::repo::get_block(&conn, id).unwrap().unwrap();
        assert_eq!(
            b.tempo_worklog_id.as_deref(),
            Some("T-123"),
            "after step {i}"
        );
    }
}

fn line_text_step(was: Option<&str>, text: &str) -> Step {
    Step::LineText {
        day: DAY.to_string(),
        ticket: key("GENAI-2248"),
        was: was.map(str::to_string),
        text: text.to_string(),
    }
}

fn stored_text(conn: &Connection) -> Option<String> {
    let k = TempoLineKey {
        day: DAY.to_string(),
        jira_issue: "GENAI-2248".to_string(),
    };
    crate::tempo_lines::line_for(conn, &k)
        .unwrap()
        .unwrap()
        .text
}

fn set_line_text(conn: &Connection, text: &str) {
    crate::tempo_lines::set_text(
        conn,
        &crate::tempo_line_contract::SetTempoLineText {
            day: DAY.to_string(),
            jira_issue: "GENAI-2248".to_string(),
            text: text.to_string(),
        },
    )
    .unwrap();
}

#[test]
fn line_text_sets_text_when_was_matches_none() {
    // catches: None treated as "differs" from an unset line
    let conn = db::open_memory().unwrap();
    hour_block(&conn, Some("GENAI-2248"));
    let mut ctx = ApplyCtx::default();
    run(
        &conn,
        &mut ctx,
        0,
        &line_text_step(None, "Lagfæring á þjónustu"),
    )
    .unwrap();
    assert_eq!(stored_text(&conn).as_deref(), Some("Lagfæring á þjónustu"));
    assert_eq!(ctx.result.done, vec!["line text set for GENAI-2248"]);
}

#[test]
fn line_text_sets_text_when_was_matches_current() {
    let conn = db::open_memory().unwrap();
    hour_block(&conn, Some("GENAI-2248"));
    set_line_text(&conn, "gamli textinn");
    let mut ctx = ApplyCtx::default();
    run(
        &conn,
        &mut ctx,
        0,
        &line_text_step(Some("gamli textinn"), "nýi textinn"),
    )
    .unwrap();
    assert_eq!(stored_text(&conn).as_deref(), Some("nýi textinn"));
}

#[test]
fn line_text_is_stale_when_text_differs_and_writes_nothing() {
    // catches: no stale check; a trimmed/case-insensitive compare
    let conn = db::open_memory().unwrap();
    hour_block(&conn, Some("GENAI-2248"));
    set_line_text(&conn, "Gamli textinn");
    for was in [Some("gamli textinn"), Some("Gamli textinn."), None] {
        let mut ctx = ApplyCtx::default();
        let err = run(&conn, &mut ctx, 0, &line_text_step(was, "nýr")).unwrap_err();
        assert_eq!(
            err.to_string(),
            crate::audit_contract::REASON_STALE,
            "{was:?}"
        );
        assert_eq!(stored_text(&conn).as_deref(), Some("Gamli textinn"));
    }
}

#[test]
fn line_text_is_stale_when_audit_saw_text_but_line_has_none() {
    // catches: Some(was) vs None current treated as equal
    let conn = db::open_memory().unwrap();
    hour_block(&conn, Some("GENAI-2248"));
    let mut ctx = ApplyCtx::default();
    let err = run(&conn, &mut ctx, 0, &line_text_step(Some("x"), "nýr")).unwrap_err();
    assert_eq!(err.to_string(), crate::audit_contract::REASON_STALE);
    assert_eq!(stored_text(&conn), None);
}

#[test]
fn line_text_with_no_blocks_for_the_ticket_fails() {
    // catches: swallowing the Ok(None) from set_text
    let conn = db::open_memory().unwrap();
    hour_block(&conn, Some("GENAI-1"));
    let mut ctx = ApplyCtx::default();
    let err = run(&conn, &mut ctx, 0, &line_text_step(None, "x")).unwrap_err();
    assert_eq!(err.to_string(), "no blocks for GENAI-2248 on 2026-11-02");
    assert!(ctx.result.done.is_empty());
}

#[test]
fn line_text_blank_clears_back_to_generated() {
    let conn = db::open_memory().unwrap();
    hour_block(&conn, Some("GENAI-2248"));
    set_line_text(&conn, "handskrifað");
    let mut ctx = ApplyCtx::default();
    run(
        &conn,
        &mut ctx,
        0,
        &line_text_step(Some("handskrifað"), "  "),
    )
    .unwrap();
    assert_eq!(stored_text(&conn), None);
}

#[test]
fn scale_pins_stay_whole_half_hours_beside_an_exact_absence_pin() {
    // 6,85 h sick (exact, absence) + 0,5 h work: 0,65 h short of 8 h. Only whole half
    // hours can go on a work ticket, so B gets +0,5 h (catches an unrounded leftover → 4140 s).
    let pins = scale_pins(
        &current(&[("APRO-2", 24_660), ("B", 1800)]),
        &ticked(&["B"]),
        28_800,
    )
    .unwrap();
    assert_eq!(pins, vec![("B".to_string(), 3600)]);
    assert!(pins.iter().all(|(_, s)| s % 1800 == 0));
}

#[test]
fn scale_pins_refuse_when_less_than_half_an_hour_is_missing() {
    // 7,85 h absence: 0,15 h short. Nothing whole to add, so it must not report success.
    assert_eq!(
        scale_pins(&current(&[("APRO-2", 28_260)]), &ticked(&["B"]), 28_800),
        Err(REASON_DAY_FULL)
    );
}
