//! Event collectors. Each module talks to one external service, turns its
//! response into [`crate::models::Event`] rows (or, for Jira, ticket cache
//! rows), and upserts via the repo layer.
//!
//! Collectors are **blocking** in Stage 2 — they are one-shot CLI
//! invocations, not long-running services. Stage 3's axum IPC server will
//! invoke them from async code via `tokio::task::spawn_blocking`.

pub mod claude_agent_files;
pub mod claude_helpers;
pub mod claude_tools;
pub mod claude_transcript_cache;
pub mod claude_transcripts;
pub mod fish;
pub mod gcal;
pub mod gcal_auth;
pub mod github;
pub mod jira;
pub mod jira_time;
pub mod meeting_ticket;
pub mod opencode;
pub mod reflog;
pub mod slack;
pub mod tempo;

/// Shared snapshot returned by every collector's public entrypoint.
#[derive(Debug, Clone, serde::Serialize, Default)]
pub struct CollectReport {
    pub source: &'static str,
    pub tickets_written: usize,
    pub events_written: usize,
    pub synced: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}
