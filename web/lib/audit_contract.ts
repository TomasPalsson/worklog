// Mirrors rust/crates/worklog-core/src/audit_contract.rs (spec 029).
// Owned by the spec; task code imports from here and never redeclares.

export const TARGET_DAY_SECONDS = 8 * 3600;
export const HALF_HOUR_SECONDS = 1800;
export const BILLABLE_TARGET_PCT = 70;

export const CHECK_IDS = [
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
] as const;
export type CheckId = (typeof CHECK_IDS)[number];

export const REASON_STALE = "changed since audit, ask in chat";
export const REASON_NO_TICKETS = "pick at least one ticket";
export const REASON_DAY_FULL = "day already at 8h";
export const REASON_NOT_OPEN = "only an open finding can be changed";

export type PeriodKind = "day" | "week" | "billing_period";

export interface AuditPeriod {
  kind: PeriodKind;
  start: string;
  end: string;
}

export interface DaySummary {
  day: string;
  work_seconds: number;
  tempo_seconds: number;
  billable_seconds: number;
}

export type BlockRef =
  | { ref: "id"; id: number }
  | { ref: "split_head"; step: number }
  | { ref: "split_tail"; step: number };

export type TicketRef =
  | { ref: "key"; key: string }
  | { ref: "created"; step: number };

export type Step =
  | { kind: "assign"; block: BlockRef; ticket: TicketRef | null }
  | { kind: "split"; block: BlockRef; first_minutes: number }
  | { kind: "duration"; block: BlockRef; minutes: number }
  | { kind: "describe"; block: BlockRef; description: string }
  | { kind: "personal"; block: BlockRef; is_personal: boolean }
  | { kind: "pin_hours"; day: string; ticket: TicketRef; seconds: number | null }
  | { kind: "create_ticket"; summary: string; description: string; account_id: string }
  | { kind: "line_text"; day: string; ticket: TicketRef; was: string | null; text: string }
  | { kind: "scale_day"; day: string; candidates: string[] };

export interface BlockFingerprint {
  block_id: number;
  started_at: string;
  ended_at: string;
  jira_issue: string | null;
}

export type FindingStatus = "open" | "applied" | "failed" | "stale";

export interface ApplyResult {
  done: string[];
  created_keys: string[];
  new_block_ids: number[];
}

export interface Finding {
  id: number;
  audit_id: number;
  day: string;
  check: string;
  title: string;
  evidence: string[];
  steps: Step[];
  expect: BlockFingerprint[];
  note: string | null;
  status: FindingStatus;
  result: ApplyResult | null;
  error: string | null;
}

export interface Audit {
  id: number;
  created_at: string;
  period: AuditPeriod;
  summary: DaySummary[];
  findings: Finding[];
}

export interface AuditListItem {
  id: number;
  created_at: string;
  period: AuditPeriod;
  findings: number;
  open: number;
  noted: number;
}

export interface SetNoteBody {
  note: string | null;
}

export interface ApplyItem {
  finding_id: number;
  scale_tickets: string[];
}

export interface ApplyBody {
  items: ApplyItem[];
}
