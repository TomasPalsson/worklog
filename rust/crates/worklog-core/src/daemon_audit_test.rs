// Tests for T003 — audit daemon routes (spec 029, FR-02, FR-05, FR-20).

use axum::body::{self, Body};
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::daemon::{router, state_from_conn, Shared};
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
    let (code, body) = call(&s, post("/audit/runs", audit(vec![finding("day_not_8h", json!([]))]))).await;
    assert_eq!(code, StatusCode::OK);
    assert!(body["id"].as_i64().unwrap() > 0);
    assert!(body["findings"][0]["id"].as_i64().unwrap() > 0);
    assert_eq!(body["findings"][0]["title"], "Röng færsla á GENAI-2247");
}

// catches: get that loses the findings or Icelandic text
#[tokio::test(flavor = "current_thread")]
async fn create_then_get_round_trips() {
    let s = state();
    let (_, created) = call(&s, post("/audit/runs", audit(vec![finding("day_not_8h", json!([]))]))).await;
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
    let (code, _) = call(&s, post("/audit/runs", audit(vec![finding("day_not_8h", steps)]))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
}

// catches: list in insertion order
#[tokio::test(flavor = "current_thread")]
async fn list_newest_first() {
    let s = state();
    let (_, a) = call(&s, post("/audit/runs", audit(vec![]))).await;
    let (_, b) = call(&s, post("/audit/runs", audit(vec![finding("day_not_8h", json!([]))]))).await;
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
    let (_, a) = call(&s, post("/audit/runs", audit(vec![finding("day_not_8h", json!([]))]))).await;
    let fid = a["findings"][0]["id"].as_i64().unwrap();
    let uri = format!("/audit/findings/{fid}/note");

    let (code, f) = call(&s, post(&uri, json!({"note": "Þetta er rétt, ég vann í gærkvöldi"}))).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(f["note"], "Þetta er rétt, ég vann í gærkvöldi");
    let (_, got) = call(&s, get(&format!("/audit/runs/{}", a["id"]))).await;
    assert_eq!(got["findings"][0]["note"], "Þetta er rétt, ég vann í gærkvöldi");

    let (_, f) = call(&s, post(&uri, json!({"note": "   "}))).await;
    assert_eq!(f["note"], Value::Null);
    let (_, f) = call(&s, post(&uri, json!({"note": null}))).await;
    assert_eq!(f["note"], Value::Null);
}

// catches: note on missing finding answered 200 or 500
#[tokio::test(flavor = "current_thread")]
async fn note_on_unknown_finding_is_not_found() {
    let (code, _) = call(&state(), post("/audit/findings/999/note", json!({"note": "x"}))).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
}
