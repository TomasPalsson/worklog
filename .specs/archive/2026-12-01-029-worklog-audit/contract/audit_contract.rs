//! Shared types for the worklog audit (spec 029): the assistant stores an
//! audit of a period with findings and exact fix steps; the Audit page
//! shows it, takes the Owner's notes and applies the approved findings.
//! Owned by the spec; task code imports from here and never redeclares.
//! Mirrored by `web/lib/audit_contract.ts`.

use serde::{Deserialize, Serialize};

/// Daemon routes.
pub const ROUTE_AUDITS: &str = "/audit/runs"; // GET list, POST create
pub const ROUTE_AUDIT: &str = "/audit/runs/:id"; // GET one
pub const ROUTE_NOTE: &str = "/audit/findings/:id/note"; // POST SetNoteBody
pub const ROUTE_FINDING: &str = "/audit/findings/:id"; // PUT NewFinding -> Finding
pub const ROUTE_APPLY: &str = "/audit/runs/:id/apply"; // POST ApplyBody

/// A scaled day totals this many seconds.
pub const TARGET_DAY_SECONDS: i64 = 8 * 3600;
/// Tempo takes only whole half hours.
pub const HALF_HOUR_SECONDS: i64 = 1800;
pub const BILLABLE_TARGET_PCT: u32 = 70;

/// The 21 checks the assistant runs. A finding's `check` is one of these.
pub const CHECK_IDS: [&str; 21] = [
    "wrong_ticket",
    "text_mismatch",
    "ignored_folder_leak",
    "day_not_8h",
    "big_unassigned",
    "mixed_block",
    "weird_text",
    "other_customer_text",
    "short_text",
    "internal_leak_text",
    "not_icelandic",
    "done_ticket",
    "account_folder_mismatch",
    "over_estimate",
    "odd_hours",
    "double_counted",
    "pin_far_from_blocks",
    "jira_time_elsewhere",
    "absence_rule",
    "billable_room",
    "personal_misclassified",
];

/// Error texts the page shows on a finding.
pub const REASON_STALE: &str = "changed since audit, ask in chat";
pub const REASON_NO_TICKETS: &str = "pick at least one ticket";
pub const REASON_DAY_FULL: &str = "day already at 8h";
pub const REASON_NOT_OPEN: &str = "only an open finding can be changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeriodKind {
    Day,
    Week,
    BillingPeriod,
}

/// Inclusive local days, `YYYY-MM-DD`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditPeriod {
    pub kind: PeriodKind,
    pub start: String,
    pub end: String,
}

/// The assistant's per-day numbers, stored as given and shown as-is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaySummary {
    pub day: String,
    pub work_seconds: i64,
    pub tempo_seconds: i64,
    pub billable_seconds: i64,
}

/// Which block a step acts on. `SplitHead`/`SplitTail` name the two halves
/// made by an earlier `Split` step (0-based index) in the same finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ref", rename_all = "snake_case")]
pub enum BlockRef {
    Id { id: i64 },
    SplitHead { step: usize },
    SplitTail { step: usize },
}

/// Which ticket a step uses. `Created` names an earlier `CreateTicket` step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ref", rename_all = "snake_case")]
pub enum TicketRef {
    Key { key: String },
    Created { step: usize },
}

/// One exact edit. Steps run in order; the first failure stops the finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Step {
    /// `ticket: None` clears the block's ticket.
    Assign {
        block: BlockRef,
        ticket: Option<TicketRef>,
    },
    Split {
        block: BlockRef,
        first_minutes: u32,
    },
    Duration {
        block: BlockRef,
        minutes: u32,
    },
    Describe {
        block: BlockRef,
        description: String,
    },
    Personal {
        block: BlockRef,
        is_personal: bool,
    },
    /// `seconds: None` clears the pin. Otherwise a multiple of 1800, ≥ 1800.
    PinHours {
        day: String,
        ticket: TicketRef,
        seconds: Option<i64>,
    },
    /// Created through the same path as `worklog ticket create`, assigned
    /// to the Owner.
    CreateTicket {
        summary: String,
        description: String,
        account_id: String,
    },
    /// Sets the day's per-ticket line text (the text a sync sends). `was` is
    /// the text when the audit was stored; apply refuses (stale) when the
    /// current text differs. Blank `text` clears it back to the generated text.
    LineText {
        day: String,
        ticket: TicketRef,
        was: Option<String>,
        text: String,
    },
    /// Pins the Owner's ticked tickets (from `ApplyItem::scale_tickets`,
    /// each one of `candidates`) so the day totals `TARGET_DAY_SECONDS`.
    ScaleDay {
        day: String,
        candidates: Vec<String>,
    },
}

/// A block as the assistant saw it. Apply refuses the finding (stale)
/// when the block is gone or any field differs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockFingerprint {
    pub block_id: i64,
    pub started_at: String,
    pub ended_at: String,
    pub jira_issue: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewFinding {
    pub day: String,
    /// One of `CHECK_IDS`.
    pub check: String,
    /// One line, plain words.
    pub title: String,
    /// Evidence lines ("Claude session 11:23–12:49 genai-infra: SharePoint fix").
    pub evidence: Vec<String>,
    /// Empty = information only; the page offers no apply for it.
    pub steps: Vec<Step>,
    pub expect: Vec<BlockFingerprint>,
}

/// Body of `POST /audit/runs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAudit {
    pub period: AuditPeriod,
    pub summary: Vec<DaySummary>,
    pub findings: Vec<NewFinding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingStatus {
    Open,
    Applied,
    Failed,
    Stale,
}

/// What an apply did, for the page and the assistant.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyResult {
    /// Plain-words line per step that ran ("block 42183 → GENAI-2205").
    pub done: Vec<String>,
    pub created_keys: Vec<String>,
    pub new_block_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub id: i64,
    pub audit_id: i64,
    pub day: String,
    pub check: String,
    pub title: String,
    pub evidence: Vec<String>,
    pub steps: Vec<Step>,
    pub expect: Vec<BlockFingerprint>,
    pub note: Option<String>,
    pub status: FindingStatus,
    pub result: Option<ApplyResult>,
    pub error: Option<String>,
}

/// `GET /audit/runs/:id`, and the body `POST /audit/runs` returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Audit {
    pub id: i64,
    /// UTC RFC3339.
    pub created_at: String,
    pub period: AuditPeriod,
    pub summary: Vec<DaySummary>,
    /// Ordered by day, then id.
    pub findings: Vec<Finding>,
}

/// One row of `GET /audit/runs`, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditListItem {
    pub id: i64,
    pub created_at: String,
    pub period: AuditPeriod,
    pub findings: u32,
    pub open: u32,
    pub noted: u32,
}

/// Body of `POST /audit/findings/:id/note`. Blank or `None` clears it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetNoteBody {
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyItem {
    pub finding_id: i64,
    /// Only for findings with a `ScaleDay` step: the tickets the Owner ticked.
    #[serde(default)]
    pub scale_tickets: Vec<String>,
}

/// Body of `POST /audit/runs/:id/apply`. Findings with a note, or not
/// `Open`, are left as they are. Returns the updated `Audit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyBody {
    pub items: Vec<ApplyItem>,
}
