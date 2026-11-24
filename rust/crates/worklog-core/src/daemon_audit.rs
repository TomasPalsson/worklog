//! Daemon routes for audits (spec 029): create, list, get, and the Owner's
//! note on a finding. Child module of `daemon.rs` (via `#[path]`) so it
//! reuses its private `with_conn`/`ApiError`.

use axum::extract::{Path as AxumPath, State};
use axum::Json;

use crate::audit_contract::{Audit, AuditListItem, Finding, NewAudit, SetNoteBody};
use crate::audit_store;

use super::{with_conn, ApiError, Shared};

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
