//! Daemon routes for audits (spec 029): create, list, get, the Owner's
//! note on a finding, and apply. Child module of `daemon.rs` (via `#[path]`) so it
//! reuses its private `with_conn`/`ApiError`.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use axum::extract::{Path as AxumPath, State};
use axum::Json;

use crate::audit_apply::{is_stale, run_step, ApplyCtx};
use crate::audit_contract::{
    ApplyBody, ApplyItem, Audit, AuditListItem, Finding, FindingStatus, NewAudit, NewFinding,
    SetNoteBody, Step, REASON_NOT_OPEN, REASON_STALE,
};
use crate::audit_store;
use crate::collectors::jira::JiraAuth;
use crate::jira_assist_contract::AssistCreateBody;
use crate::secrets;

use super::daemon_assist::create_assisted;
use super::{with_conn, ApiError, Shared};

/// Jira credentials and the account field id, when both are configured.
pub type JiraConfig = Option<(JiraAuth, String)>;

// Keyed by the daemon state's address as well as the audit id, so two
// daemons in one process (tests) never block each other.
static IN_FLIGHT: Mutex<Option<HashSet<(usize, i64)>>> = Mutex::new(None);

pub struct ApplyLock(usize, i64);

impl ApplyLock {
    pub fn take(state: &Shared, audit_id: i64) -> Result<Self, ApiError> {
        let key = (std::sync::Arc::as_ptr(state) as usize, audit_id);
        let mut set = IN_FLIGHT.lock().unwrap();
        if !set.get_or_insert_with(HashSet::new).insert(key) {
            return Err(ApiError::Conflict(anyhow::anyhow!(
                "audit {audit_id} is already being applied"
            )));
        }
        Ok(Self(key.0, key.1))
    }
}

impl Drop for ApplyLock {
    fn drop(&mut self) {
        if let Some(set) = IN_FLIGHT.lock().unwrap().as_mut() {
            set.remove(&(self.0, self.1));
        }
    }
}

pub async fn create(
    State(state): State<Shared>,
    Json(body): Json<NewAudit>,
) -> Result<Json<Audit>, ApiError> {
    let audit = with_conn(state, move |c| audit_store::create_audit(c, &body))
        .await
        .map_err(|e| {
            // The store refuses a bad audit with a plain error; only a database
            // failure is ours.
            if e.chain().any(|c| c.is::<rusqlite::Error>()) {
                ApiError::Internal(e)
            } else {
                ApiError::BadRequest(e)
            }
        })?;
    Ok(Json(audit))
}

pub async fn list(State(state): State<Shared>) -> Result<Json<Vec<AuditListItem>>, ApiError> {
    Ok(Json(with_conn(state, audit_store::list_audits).await?))
}

pub async fn get_one(
    State(state): State<Shared>,
    AxumPath(id): AxumPath<i64>,
) -> Result<Json<Audit>, ApiError> {
    with_conn(state, move |c| audit_store::get_audit(c, id))
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::NotFound(anyhow::anyhow!("audit {id} not found")))
}

pub async fn set_note(
    State(state): State<Shared>,
    AxumPath(id): AxumPath<i64>,
    Json(body): Json<SetNoteBody>,
) -> Result<Json<Finding>, ApiError> {
    with_conn(state, move |c| {
        audit_store::set_note(c, id, body.note.as_deref())
    })
    .await?
    .map(Json)
    .ok_or_else(|| ApiError::NotFound(anyhow::anyhow!("finding {id} not found")))
}

pub async fn update_finding(
    State(state): State<Shared>,
    AxumPath(id): AxumPath<i64>,
    Json(body): Json<NewFinding>,
) -> Result<Json<Finding>, ApiError> {
    with_conn(state, move |c| audit_store::update_finding(c, id, &body))
        .await
        .map_err(|e| {
            if e.to_string() == REASON_NOT_OPEN {
                ApiError::Conflict(e)
            } else if e.chain().any(|c| c.is::<rusqlite::Error>()) {
                ApiError::Internal(e)
            } else {
                ApiError::BadRequest(e)
            }
        })?
        .map(Json)
        .ok_or_else(|| ApiError::NotFound(anyhow::anyhow!("finding {id} not found")))
}

pub async fn apply(
    State(state): State<Shared>,
    AxumPath(id): AxumPath<i64>,
    Json(body): Json<ApplyBody>,
) -> Result<Json<Audit>, ApiError> {
    let jira = JiraAuth::from_secrets().ok().zip(
        secrets::get("jira_account_field_id")
            .ok()
            .flatten()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty()),
    );
    apply_with(state, jira, id, body).await.map(Json)
}

fn api_message(e: ApiError) -> String {
    match e {
        ApiError::BadRequest(e)
        | ApiError::NotFound(e)
        | ApiError::Forbidden(e)
        | ApiError::Conflict(e)
        | ApiError::BadGateway(e)
        | ApiError::Internal(e) => format!("{e:#}"),
    }
}

/// Applies the ticked findings one at a time. A finding that fails or is
/// stale is recorded and the rest still run.
pub async fn apply_with(
    state: Shared,
    jira: JiraConfig,
    audit_id: i64,
    body: ApplyBody,
) -> Result<Audit, ApiError> {
    let _lock = ApplyLock::take(&state, audit_id)?;
    let audit = with_conn(state.clone(), move |c| audit_store::get_audit(c, audit_id))
        .await?
        .ok_or_else(|| ApiError::NotFound(anyhow::anyhow!("audit {audit_id} not found")))?;
    let items: HashMap<i64, ApplyItem> =
        body.items.into_iter().map(|i| (i.finding_id, i)).collect();
    for finding in audit.findings {
        let Some(item) = items.get(&finding.id) else {
            continue;
        };
        if finding.status != FindingStatus::Open
            || finding.note.is_some()
            || finding.steps.is_empty()
        {
            continue;
        }
        apply_finding(&state, &jira, finding, item.scale_tickets.clone()).await?;
    }
    with_conn(state, move |c| audit_store::get_audit(c, audit_id))
        .await?
        .ok_or_else(|| ApiError::NotFound(anyhow::anyhow!("audit {audit_id} not found")))
}

async fn apply_finding(
    state: &Shared,
    jira: &JiraConfig,
    finding: Finding,
    scale_tickets: Vec<String>,
) -> Result<(), ApiError> {
    let id = finding.id;
    let expect = finding.expect.clone();
    if with_conn(state.clone(), move |c| is_stale(c, &expect)).await? {
        with_conn(state.clone(), move |c| {
            audit_store::record_outcome(c, id, FindingStatus::Stale, None, Some(REASON_STALE))
        })
        .await?;
        return Ok(());
    }
    let mut ctx = ApplyCtx::default();
    let mut failure = None;
    for (index, step) in finding.steps.iter().enumerate() {
        let outcome = match step {
            Step::CreateTicket {
                summary,
                description,
                account_id,
            } => {
                create_ticket(
                    state,
                    jira,
                    &mut ctx,
                    index,
                    summary,
                    description,
                    account_id,
                )
                .await
            }
            _ => {
                let (step, tickets) = (step.clone(), scale_tickets.clone());
                let (back, outcome) = with_conn(state.clone(), move |c| {
                    let mut ctx = ctx;
                    let outcome = run_step(c, &mut ctx, index, &step, &tickets);
                    Ok((ctx, outcome))
                })
                .await?;
                ctx = back;
                outcome.map_err(|e| format!("{e:#}"))
            }
        };
        if let Err(message) = outcome {
            failure = Some(message);
            break;
        }
    }
    with_conn(state.clone(), move |c| match &failure {
        None => audit_store::record_outcome(c, id, FindingStatus::Applied, Some(&ctx.result), None),
        Some(e) => {
            let status = if e == REASON_STALE {
                FindingStatus::Stale
            } else {
                FindingStatus::Failed
            };
            audit_store::record_outcome(c, id, status, Some(&ctx.result), Some(e))
        }
    })
    .await?;
    Ok(())
}

async fn create_ticket(
    state: &Shared,
    jira: &JiraConfig,
    ctx: &mut ApplyCtx,
    index: usize,
    summary: &str,
    description: &str,
    account_id: &str,
) -> Result<(), String> {
    let (auth, field_id) = jira
        .clone()
        .ok_or_else(|| "Jira is not configured".to_string())?;
    let body = AssistCreateBody {
        summary: summary.to_string(),
        description: description.to_string(),
        account_id: account_id.to_string(),
        guessed_account_id: None,
        clues: vec![],
        assignee_account_id: None,
        unassigned: false,
        estimate_seconds: None,
    };
    let created = create_assisted(state.clone(), auth, field_id, body)
        .await
        .map_err(api_message)?;
    ctx.record_created(index, created.key);
    Ok(())
}
