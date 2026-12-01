// Tests for T003 — audit daemon routes (spec 029, FR-02, FR-05, FR-20).

use axum::body::{self, Body};
use axum::http::{Request, StatusCode};
use httpmock::prelude::*;
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::audit_contract::{ApplyBody, ApplyItem, Audit, FindingStatus, NewAudit};
use crate::collectors::jira::JiraAuth;
use crate::daemon::daemon_audit::{apply_with, ApplyLock, JiraConfig};
use crate::daemon::{router, state_from_conn, ApiError, Shared};
use crate::db::open_memory;

async fn call(state: &Shared, request: Request<Body>) -> (StatusCode, Value) {
    let response = router(state.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

fn post(uri: &str, body: Value) -> Request<Body> {
    Request::post(uri)
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap()
}

fn get(uri: &str) -> Request<Body> {
    Request::get(uri).body(Body::empty()).unwrap()
}

fn finding(check: &str, steps: Value) -> Value {
    json!({
        "day": "2026-11-02",
        "check": check,
        "title": "Röng færsla á GENAI-2247",
        "evidence": ["Claude session 11:23–12:49 þjónusta"],
        "steps": steps,
        "expect": [],
    })
}

fn audit(findings: Vec<Value>) -> Value {
    json!({
        "period": {"kind": "week", "start": "2026-11-02", "end": "2026-11-08"},
        "summary": [{"day": "2026-11-02", "work_seconds": 28800, "tempo_seconds": 27000, "billable_seconds": 19800}],
        "findings": findings,
    })
}

fn state() -> Shared {
    state_from_conn(open_memory().unwrap())
}

// catches: a handler that returns the input instead of the stored row (no id)
#[tokio::test(flavor = "current_thread")]
async fn post_audit_returns_id() {
    let s = state();
    let (code, body) = call(
        &s,
        post("/audit/runs", audit(vec![finding("day_not_8h", json!([]))])),
    )
    .await;
    assert_eq!(code, StatusCode::OK);
    assert!(body["id"].as_i64().unwrap() > 0);
    assert!(body["findings"][0]["id"].as_i64().unwrap() > 0);
    assert_eq!(body["findings"][0]["title"], "Röng færsla á GENAI-2247");
}

// catches: get that loses the findings or Icelandic text
#[tokio::test(flavor = "current_thread")]
async fn create_then_get_round_trips() {
    let s = state();
    let (_, created) = call(
        &s,
        post("/audit/runs", audit(vec![finding("day_not_8h", json!([]))])),
    )
    .await;
    let (code, got) = call(&s, get(&format!("/audit/runs/{}", created["id"]))).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(got, created);
}

// catches: unknown check swallowed or reported as 500; partial insert kept
#[tokio::test(flavor = "current_thread")]
async fn bad_audit_refused() {
    let s = state();
    let good = finding("day_not_8h", json!([]));
    let bad = finding("no_such_check", json!([]));
    let (code, body) = call(&s, post("/audit/runs", audit(vec![good, bad]))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    assert!(body.to_string().contains("no_such_check"), "{body}");
    let (_, list) = call(&s, get("/audit/runs")).await;
    assert_eq!(list, json!([]));
}

// catches: forward step reference accepted, or refused as 500
#[tokio::test(flavor = "current_thread")]
async fn forward_step_reference_refused() {
    let s = state();
    let steps = json!([{"kind": "describe", "block": {"ref": "split_head", "step": 1}, "description": "x"}]);
    let (code, _) = call(
        &s,
        post("/audit/runs", audit(vec![finding("day_not_8h", steps)])),
    )
    .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
}

// catches: list in insertion order
#[tokio::test(flavor = "current_thread")]
async fn list_newest_first() {
    let s = state();
    let (_, a) = call(&s, post("/audit/runs", audit(vec![]))).await;
    let (_, b) = call(
        &s,
        post("/audit/runs", audit(vec![finding("day_not_8h", json!([]))])),
    )
    .await;
    let (code, list) = call(&s, get("/audit/runs")).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(list[0]["id"], b["id"]);
    assert_eq!(list[1]["id"], a["id"]);
    assert_eq!(list[0]["findings"], 1);
}

// catches: unknown id answered 200/null or 500
#[tokio::test(flavor = "current_thread")]
async fn get_unknown_audit_is_not_found() {
    let (code, _) = call(&state(), get("/audit/runs/999")).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
}

// catches: note not persisted; blank note kept; Icelandic mangled
#[tokio::test(flavor = "current_thread")]
async fn set_note_persists_and_blank_clears() {
    let s = state();
    let (_, a) = call(
        &s,
        post("/audit/runs", audit(vec![finding("day_not_8h", json!([]))])),
    )
    .await;
    let fid = a["findings"][0]["id"].as_i64().unwrap();
    let uri = format!("/audit/findings/{fid}/note");

    let (code, f) = call(
        &s,
        post(&uri, json!({"note": "Þetta er rétt, ég vann í gærkvöldi"})),
    )
    .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(f["note"], "Þetta er rétt, ég vann í gærkvöldi");
    let (_, got) = call(&s, get(&format!("/audit/runs/{}", a["id"]))).await;
    assert_eq!(
        got["findings"][0]["note"],
        "Þetta er rétt, ég vann í gærkvöldi"
    );

    let (_, f) = call(&s, post(&uri, json!({"note": "   "}))).await;
    assert_eq!(f["note"], Value::Null);
    let (_, f) = call(&s, post(&uri, json!({"note": null}))).await;
    assert_eq!(f["note"], Value::Null);
}

// catches: note on missing finding answered 200 or 500
#[tokio::test(flavor = "current_thread")]
async fn note_on_unknown_finding_is_not_found() {
    let (code, _) = call(
        &state(),
        post("/audit/findings/999/note", json!({"note": "x"})),
    )
    .await;
    assert_eq!(code, StatusCode::NOT_FOUND);
}

// ---- T007: apply ----

const DAY: &str = "2026-11-02";
const FIELD: &str = "customfield_10100";

async fn seed_block(s: &Shared, issue: Option<&str>, start: &str, end: &str, secs: i64) -> i64 {
    let c = s.conn.lock().await;
    c.execute(
        "INSERT INTO blocks (day, jira_issue, started_at, ended_at, duration_seconds)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![DAY, issue, start, end, secs],
    )
    .unwrap();
    c.last_insert_rowid()
}

async fn hour_block(s: &Shared, issue: Option<&str>) -> i64 {
    seed_block(
        s,
        issue,
        "2026-11-02T09:00:00+00:00",
        "2026-11-02T10:00:00+00:00",
        3600,
    )
    .await
}

async fn block_issue(s: &Shared, id: i64) -> Option<String> {
    let c = s.conn.lock().await;
    crate::repo::get_block(&c, id).unwrap().unwrap().jira_issue
}

fn fp(id: i64, issue: Option<&str>) -> Value {
    json!({"block_id": id, "started_at": "2026-11-02T09:00:00+00:00",
           "ended_at": "2026-11-02T10:00:00+00:00", "jira_issue": issue})
}

fn assign(block: i64, key: &str) -> Value {
    json!({"kind": "assign", "block": {"ref": "id", "id": block}, "ticket": {"ref": "key", "key": key}})
}

fn with_expect(mut f: Value, expect: Value) -> Value {
    f["expect"] = expect;
    f
}

async fn store(s: &Shared, findings: Vec<Value>) -> Audit {
    let new: NewAudit = serde_json::from_value(audit(findings)).unwrap();
    let c = s.conn.lock().await;
    crate::audit_store::create_audit(&c, &new).unwrap()
}

fn items(ids: &[i64]) -> ApplyBody {
    ApplyBody {
        items: ids
            .iter()
            .map(|&finding_id| ApplyItem {
                finding_id,
                scale_tickets: vec![],
            })
            .collect(),
    }
}

async fn run(s: &Shared, audit_id: i64, body: ApplyBody) -> Audit {
    match apply_with(s.clone(), None, audit_id, body).await {
        Ok(a) => a,
        Err(_) => panic!("apply failed"),
    }
}

// catches: steps not run, status not recorded, result not stored
#[tokio::test(flavor = "current_thread")]
async fn apply_runs_steps_and_records_applied() {
    let s = state();
    let b = hour_block(&s, None).await;
    let a = store(
        &s,
        vec![with_expect(
            finding("wrong_ticket", json!([assign(b, "GENAI-2205")])),
            json!([fp(b, None)]),
        )],
    )
    .await;
    let out = run(&s, a.id, items(&[a.findings[0].id])).await;
    let f = &out.findings[0];
    assert_eq!(f.status, FindingStatus::Applied);
    assert_eq!(f.error, None);
    assert_eq!(
        f.result.as_ref().unwrap().done,
        vec![format!("block {b} → GENAI-2205")]
    );
    assert_eq!(block_issue(&s, b).await.as_deref(), Some("GENAI-2205"));
}

// catches: stale check skipped; stale reported as failed; steps run anyway
#[tokio::test(flavor = "current_thread")]
async fn stale_finding_is_marked_stale_and_changes_nothing() {
    let s = state();
    let b = hour_block(&s, Some("GENAI-1")).await;
    let a = store(
        &s,
        vec![with_expect(
            finding("wrong_ticket", json!([assign(b, "GENAI-2205")])),
            json!([fp(b, Some("GENAI-9"))]),
        )],
    )
    .await;
    let out = run(&s, a.id, items(&[a.findings[0].id])).await;
    let f = &out.findings[0];
    assert_eq!(f.status, FindingStatus::Stale);
    assert_eq!(f.error.as_deref(), Some("changed since audit, ask in chat"));
    assert_eq!(f.result, None);
    assert_eq!(block_issue(&s, b).await.as_deref(), Some("GENAI-1"));
}

// catches: a missing block treated as fresh
#[tokio::test(flavor = "current_thread")]
async fn finding_for_a_deleted_block_is_stale() {
    let s = state();
    let step =
        json!([{"kind": "describe", "block": {"ref": "id", "id": 98765}, "description": "x"}]);
    let a = store(
        &s,
        vec![with_expect(
            finding("wrong_ticket", step),
            json!([fp(98765, None)]),
        )],
    )
    .await;
    let f = &run(&s, a.id, items(&[a.findings[0].id])).await.findings[0];
    assert_eq!(f.status, FindingStatus::Stale);
}

// catches: a noted finding applied (FR-18); an unlisted finding applied; an applied finding re-run
#[tokio::test(flavor = "current_thread")]
async fn noted_unlisted_and_already_applied_findings_are_left_alone() {
    let s = state();
    let b1 = hour_block(&s, None).await;
    let b2 = hour_block(&s, None).await;
    let b3 = hour_block(&s, None).await;
    let split = json!([{"kind": "split", "block": {"ref": "id", "id": b3}, "first_minutes": 20}]);
    let a = store(
        &s,
        vec![
            finding("wrong_ticket", json!([assign(b1, "GENAI-1")])),
            finding("wrong_ticket", json!([assign(b2, "GENAI-2")])),
            finding("mixed_block", split),
        ],
    )
    .await;
    let (f1, f3) = (a.findings[0].id, a.findings[2].id);
    {
        let c = s.conn.lock().await;
        crate::audit_store::set_note(&c, f1, Some("leave it")).unwrap();
    }
    let out = run(&s, a.id, items(&[f1, f3])).await;
    assert_eq!(out.findings[0].status, FindingStatus::Open);
    assert_eq!(out.findings[1].status, FindingStatus::Open);
    assert_eq!(out.findings[2].status, FindingStatus::Applied);
    assert_eq!(block_issue(&s, b1).await, None);
    assert_eq!(block_issue(&s, b2).await, None);
    let again = run(&s, a.id, items(&[f3])).await;
    assert_eq!(
        again.findings[2]
            .result
            .as_ref()
            .unwrap()
            .new_block_ids
            .len(),
        1
    );
}

// catches: failure aborting the whole call; later steps running after a failure;
// the failed finding losing what its earlier steps did
#[tokio::test(flavor = "current_thread")]
async fn a_failed_step_stops_its_finding_and_the_next_finding_still_runs() {
    let s = state();
    let (b1, b2, b3) = (
        hour_block(&s, None).await,
        hour_block(&s, None).await,
        hour_block(&s, None).await,
    );
    let a = store(
        &s,
        vec![
            finding(
                "wrong_ticket",
                json!([
                    assign(b1, "GENAI-1"),
                    assign(98765, "GENAI-1"),
                    assign(b2, "GENAI-1")
                ]),
            ),
            finding("wrong_ticket", json!([assign(b3, "GENAI-3")])),
        ],
    )
    .await;
    let out = run(&s, a.id, items(&[a.findings[0].id, a.findings[1].id])).await;
    let f = &out.findings[0];
    assert_eq!(f.status, FindingStatus::Failed);
    assert!(f.error.as_deref().is_some_and(|e| !e.is_empty()));
    assert_eq!(
        f.result.as_ref().unwrap().done,
        vec![format!("block {b1} → GENAI-1")]
    );
    assert_eq!(block_issue(&s, b2).await, None);
    assert_eq!(out.findings[1].status, FindingStatus::Applied);
    assert_eq!(block_issue(&s, b3).await.as_deref(), Some("GENAI-3"));
}

// catches: split-half references resolved against the wrong half or not at all
#[tokio::test(flavor = "current_thread")]
async fn a_step_can_name_the_halves_of_an_earlier_split() {
    let s = state();
    let b = hour_block(&s, None).await;
    let steps = json!([
        {"kind": "split", "block": {"ref": "id", "id": b}, "first_minutes": 20},
        {"kind": "assign", "block": {"ref": "split_tail", "step": 0}, "ticket": {"ref": "key", "key": "GENAI-7"}},
    ]);
    let a = store(&s, vec![finding("mixed_block", steps)]).await;
    let out = run(&s, a.id, items(&[a.findings[0].id])).await;
    let r = out.findings[0].result.as_ref().unwrap();
    assert_eq!(out.findings[0].status, FindingStatus::Applied);
    assert_eq!(r.new_block_ids.len(), 1);
    assert_eq!(
        block_issue(&s, r.new_block_ids[0]).await.as_deref(),
        Some("GENAI-7")
    );
    assert_eq!(block_issue(&s, b).await, None);
}

// catches: scale ignoring the ticked tickets, or missing the 8h total
#[tokio::test(flavor = "current_thread")]
async fn scale_day_uses_the_ticked_tickets_and_reaches_eight_hours() {
    let s = state();
    seed_block(
        &s,
        Some("GENAI-1"),
        "2026-11-02T08:00:00+00:00",
        "2026-11-02T12:00:00+00:00",
        14400,
    )
    .await;
    seed_block(
        &s,
        Some("GENAI-2"),
        "2026-11-02T12:00:00+00:00",
        "2026-11-02T14:00:00+00:00",
        7200,
    )
    .await;
    let step = json!([{"kind": "scale_day", "day": DAY, "candidates": ["GENAI-1", "GENAI-2"]}]);
    let a = store(&s, vec![finding("day_not_8h", step)]).await;
    let body = ApplyBody {
        items: vec![ApplyItem {
            finding_id: a.findings[0].id,
            scale_tickets: vec!["GENAI-1".into(), "GENAI-2".into()],
        }],
    };
    let out = run(&s, a.id, body).await;
    assert_eq!(out.findings[0].status, FindingStatus::Applied);
    let c = s.conn.lock().await;
    let total: i64 = crate::tempo_lines::lines_for_day(&c, DAY)
        .unwrap()
        .iter()
        .map(|l| l.effective_seconds)
        .sum();
    assert_eq!(total, 28800);
}

// catches: scale with nothing ticked silently applied
#[tokio::test(flavor = "current_thread")]
async fn scale_day_with_no_tickets_ticked_fails_with_the_reason() {
    let s = state();
    seed_block(
        &s,
        Some("GENAI-1"),
        "2026-11-02T08:00:00+00:00",
        "2026-11-02T10:00:00+00:00",
        7200,
    )
    .await;
    let step = json!([{"kind": "scale_day", "day": DAY, "candidates": ["GENAI-1"]}]);
    let a = store(&s, vec![finding("day_not_8h", step)]).await;
    let out = run(&s, a.id, items(&[a.findings[0].id])).await;
    assert_eq!(out.findings[0].status, FindingStatus::Failed);
    assert_eq!(
        out.findings[0].error.as_deref(),
        Some("pick at least one ticket")
    );
}

// catches: unknown audit answered 200 or 500
#[tokio::test(flavor = "current_thread")]
async fn apply_to_unknown_audit_is_not_found() {
    let r = apply_with(state(), None, 999, items(&[1])).await;
    assert!(matches!(r, Err(ApiError::NotFound(_))));
}

// catches: no in-flight guard; guard shared across audits; guard never released
#[tokio::test(flavor = "current_thread")]
async fn second_apply_while_one_is_running_is_a_conflict() {
    let s = state();
    let a = store(&s, vec![]).await;
    let other = store(&s, vec![]).await;
    {
        let _held = ApplyLock::take(&s, a.id).ok().unwrap();
        let r = apply_with(s.clone(), None, a.id, items(&[])).await;
        assert!(matches!(r, Err(ApiError::Conflict(_))));
        assert!(apply_with(s.clone(), None, other.id, items(&[]))
            .await
            .is_ok());
    }
    assert!(apply_with(s.clone(), None, a.id, items(&[])).await.is_ok());
}

// catches: a failed apply leaving the audit locked
#[tokio::test(flavor = "current_thread")]
async fn lock_is_released_after_an_error() {
    let s = state();
    assert!(apply_with(s.clone(), None, 999, items(&[])).await.is_err());
    let a = store(&s, vec![]).await;
    assert!(apply_with(s.clone(), None, a.id, items(&[])).await.is_ok());
}

// catches: create ticket without Jira config panicking or aborting the call
#[tokio::test(flavor = "current_thread")]
async fn create_ticket_without_jira_config_fails_the_finding() {
    let s = state();
    let step =
        json!([{"kind": "create_ticket", "summary": "s", "description": "d", "account_id": "42"}]);
    let a = store(&s, vec![finding("big_unassigned", step)]).await;
    let out = run(&s, a.id, items(&[a.findings[0].id])).await;
    assert_eq!(out.findings[0].status, FindingStatus::Failed);
    assert_eq!(
        out.findings[0].error.as_deref(),
        Some("Jira is not configured")
    );
}

fn fake_jira(server: &MockServer) -> JiraConfig {
    server.mock(|when, then| {
        when.method(GET).path("/rest/api/3/myself");
        then.status(200).json_body(json!({"accountId": "me:1"}));
    });
    server.mock(|when, then| {
        when.method(GET)
            .path("/rest/api/3/issue/createmeta/GENAI/issuetypes");
        then.status(200)
            .json_body(json!({"issueTypes": [{"id": "7", "name": "Story"}]}));
    });
    server.mock(|when, then| {
        when.method(GET)
            .path("/rest/api/3/issue/createmeta/GENAI/issuetypes/7");
        then.status(200).json_body(json!({"fields": [
            {"fieldId": FIELD, "allowedValues": [{"id": "42", "name": "Acme"}]}
        ]}));
    });
    server.mock(|when, then| {
        when.method(POST).path("/rest/api/3/issue");
        then.status(201)
            .json_body(json!({"id": "900", "key": "GENAI-900"}));
    });
    server.mock(|when, then| {
        when.method(GET).path("/rest/api/3/issue/GENAI-900/transitions");
        then.status(200).json_body(json!({"transitions": [
            {"id": "11", "name": "Start", "to": {"name": "In Progress", "statusCategory": {"key": "indeterminate"}}}
        ]}));
    });
    server.mock(|when, then| {
        when.method(POST)
            .path("/rest/api/3/issue/GENAI-900/transitions");
        then.status(204);
    });
    server.mock(|when, then| {
        when.method(GET)
            .path("/rest/api/3/issue/GENAI-900")
            .query_param("fields", "status");
        then.status(200).json_body(json!({"fields": {"status": {
            "name": "In Progress", "statusCategory": {"key": "indeterminate"}}}}));
    });
    Some((
        JiraAuth {
            base_url: server.base_url(),
            email: "me@example.com".into(),
            token: "t".into(),
        },
        FIELD.into(),
    ))
}

// catches: created key not recorded; a later step unable to name the created ticket;
// a rejected account recorded as applied
#[tokio::test(flavor = "current_thread")]
async fn created_ticket_is_recorded_and_later_steps_can_use_it() {
    let s = state();
    let server = MockServer::start();
    let jira = fake_jira(&server);
    let b = hour_block(&s, None).await;
    let steps = json!([
        {"kind": "create_ticket", "summary": "Þjónusta", "description": "d", "account_id": "42"},
        {"kind": "assign", "block": {"ref": "id", "id": b}, "ticket": {"ref": "created", "step": 0}},
    ]);
    let a = store(&s, vec![finding("big_unassigned", steps)]).await;
    let out = apply_with(s.clone(), jira.clone(), a.id, items(&[a.findings[0].id]))
        .await
        .ok()
        .unwrap();
    let f = &out.findings[0];
    assert_eq!(f.status, FindingStatus::Applied, "{:?}", f.error);
    assert_eq!(
        f.result.as_ref().unwrap().created_keys,
        vec!["GENAI-900".to_string()]
    );
    assert_eq!(block_issue(&s, b).await.as_deref(), Some("GENAI-900"));

    let bad = json!([{"kind": "create_ticket", "summary": "s", "description": "d", "account_id": "nope"}]);
    let a2 = store(&s, vec![finding("big_unassigned", bad)]).await;
    let out = apply_with(s.clone(), jira, a2.id, items(&[a2.findings[0].id]))
        .await
        .ok()
        .unwrap();
    assert_eq!(out.findings[0].status, FindingStatus::Failed);
    assert!(out.findings[0]
        .result
        .as_ref()
        .unwrap()
        .created_keys
        .is_empty());
}

fn line_text(was: Value, text: &str) -> Value {
    json!({"kind": "line_text", "day": DAY, "ticket": {"ref": "key", "key": "GENAI-2248"},
           "was": was, "text": text})
}

async fn line_text_now(s: &Shared) -> Option<String> {
    let c = s.conn.lock().await;
    let k = crate::tempo_line_contract::TempoLineKey {
        day: DAY.to_string(),
        jira_issue: "GENAI-2248".to_string(),
    };
    crate::tempo_lines::line_for(&c, &k).unwrap().unwrap().text
}

// catches: line_text not routed through run_step; applied status not recorded
#[tokio::test(flavor = "current_thread")]
async fn line_text_finding_is_applied() {
    let s = state();
    hour_block(&s, Some("GENAI-2248")).await;
    let a = store(
        &s,
        vec![finding("short_text", json!([line_text(Value::Null, "Lagfæring á þjónustu")]))],
    )
    .await;
    let out = run(&s, a.id, items(&[a.findings[0].id])).await;
    let f = &out.findings[0];
    assert_eq!(f.status, FindingStatus::Applied);
    assert_eq!(f.result.as_ref().unwrap().done, vec!["line text set for GENAI-2248"]);
    assert_eq!(line_text_now(&s).await.as_deref(), Some("Lagfæring á þjónustu"));
}

// catches: a stale line text recorded as failed instead of stale
#[tokio::test(flavor = "current_thread")]
async fn line_text_that_changed_since_the_audit_is_stale_not_failed() {
    let s = state();
    hour_block(&s, Some("GENAI-2248")).await;
    let a = store(
        &s,
        vec![finding("short_text", json!([line_text(json!("gamall"), "nýr")]))],
    )
    .await;
    let out = run(&s, a.id, items(&[a.findings[0].id])).await;
    let f = &out.findings[0];
    assert_eq!(f.status, FindingStatus::Stale);
    assert_eq!(f.error.as_deref(), Some("changed since audit, ask in chat"));
    assert_eq!(line_text_now(&s).await, None);
}

fn put(uri: &str, body: Value) -> Request<Body> {
    Request::put(uri)
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap()
}

// catches: PUT route missing; wrong status mapping for refused, unknown and bad bodies
#[tokio::test(flavor = "current_thread")]
async fn put_finding_replaces_open_refuses_applied_and_unknown() {
    let s = state();
    let (_, a) = call(
        &s,
        post("/audit/runs", audit(vec![finding("day_not_8h", json!([]))])),
    )
    .await;
    let fid = a["findings"][0]["id"].as_i64().unwrap();
    let uri = format!("/audit/findings/{fid}");
    let mut body = finding("short_text", json!([]));
    body["title"] = json!("Lagfærð færsla");

    let (code, f) = call(&s, put(&uri, body.clone())).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(f["id"], fid);
    assert_eq!(f["title"], "Lagfærð færsla");
    assert_eq!(f["check"], "short_text");
    let (_, got) = call(&s, get(&format!("/audit/runs/{}", a["id"]))).await;
    assert_eq!(got["findings"][0]["title"], "Lagfærð færsla");

    let mut bad = body.clone();
    bad["check"] = json!("nope");
    let (code, _) = call(&s, put(&uri, bad)).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);

    let (code, _) = call(&s, put("/audit/findings/999", body.clone())).await;
    assert_eq!(code, StatusCode::NOT_FOUND);

    {
        let c = s.conn.lock().await;
        crate::audit_store::record_outcome(&c, fid, FindingStatus::Applied, None, None).unwrap();
    }
    let (code, e) = call(&s, put(&uri, body)).await;
    assert_eq!(code, StatusCode::CONFLICT);
    assert_eq!(e["error"], crate::audit_contract::REASON_NOT_OPEN);
}
