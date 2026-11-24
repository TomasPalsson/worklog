# Design: Worklog audit

## 1. Contract file + language

Contract: `rust/crates/worklog-core/src/audit_contract.rs`, mirrored by `web/lib/audit_contract.ts`.
Drafts live in `.specs/029-worklog-audit/contract/`; T001 copies them in byte for byte.

| canonical | identifier | plural | defined in | banned synonyms |
|---|---|---|---|---|
| audit | `Audit` / `audit_id` | audits | audit_contract | review, run (in code), report |
| finding | `Finding` / `finding_id` | findings | audit_contract | item, suggestion, issue |
| step | `Step` | steps | audit_contract | action, op, fix |
| note | `note` | notes | audit_contract | comment, feedback |
| fingerprint | `BlockFingerprint` / `expect` | — | audit_contract | snapshot, guard |
| check | `check` (one of `CHECK_IDS`) | checks | audit_contract | rule, kind |

Times: `created_at` UTC RFC3339; days `YYYY-MM-DD` local. Hours are integer seconds, multiples of `HALF_HOUR_SECONDS` for pins.

## 2. Trust boundaries

| boundary | untrusted input | parse fn | failure granularity |
|---|---|---|---|
| `POST /audit/runs` body | assistant-written JSON | serde into `NewAudit`; reject `check` not in `CHECK_IDS`, steps referring to a later or non-split step | whole request 400 |
| stored JSON columns | rows older than the code | serde on read; a row that fails to parse → 500 naming the finding id | one request |
| `POST /audit/runs/:id/apply` | page body | serde into `ApplyBody` | per finding (status + error) |

## 3. Error taxonomy

Reuse `daemon::ApiError` (BadRequest 400, NotFound 404, Internal 500). Per-finding apply failures are not HTTP errors: they land in `Finding.status = failed | stale` with `Finding.error` text; the route still returns 200 with the updated `Audit`. Fixed texts: `REASON_STALE`, `REASON_NO_TICKETS`, `REASON_DAY_FULL`.

## 4. Module boundaries

- `audit_contract.rs` · types only · exports: everything in it
- `audit_store.rs` · may import: audit_contract, rusqlite · exports: `create_audit, list_audits, get_audit, set_note, record_outcome`
- `audit_apply.rs` · may import: audit_contract, block_service, tempo_lines, tempo_line_contract · exports: `is_stale, scale_pins, ApplyCtx, run_step`
- `daemon_audit.rs` · may import: super::{with_conn, ApiError, Shared}, audit_store, audit_apply, daemon_assist · exports: handlers
- `worklog-cli/src/audit_cmd.rs` · may import: daemon_client, audit_contract · exports: `run_audit`
- web: `lib/daemonAudit.ts` (daemon calls) → `app/actions-audit.ts` (server actions) → `components/Audit*.tsx`
Anything not listed is a bug. Tempo clients (`tempo::*`, sync) are never imported by any audit module (FR-01).

## 5. Shared resources

| resource | constructed by | passed how | received by |
|---|---|---|---|
| DB connection | daemon | `with_conn(state, |conn| ..)` | store + apply fns take `&Connection` |
| Jira create | `daemon_assist::create_assisted(state, auth, field_id, AssistCreateBody)` | called by `daemon_audit` only | — |
| migration number | T002 owns the `SCHEMA_VERSION` bump | — | — |

## 6. Deliberately duplicated

- none — because every edit reuses `block_service` / `tempo_lines::pin_hours`; the audit adds no second edit path.

## 7. Decisions

- In the context of applying, facing chained steps (split then assign the tail; create then assign) whose ids exist only after earlier steps run, we chose one daemon route `POST /audit/runs/:id/apply` that runs steps in-process via `audit_apply::run_step(conn, &mut ApplyCtx, index, &Step, scale_tickets)`, and rejected the page calling the existing per-block endpoints one by one, to keep the stale check and step references in one place, accepting one more route. Makes hard: daemon_audit.rs, audit_apply.rs.
- In the context of storage, facing nested steps/evidence of many shapes, we chose two tables (`audit_runs`, `audit_findings`) with JSON text columns for period, summary, evidence, steps, expect and result, and rejected one table per step kind, to keep the schema to two tables, accepting no SQL queries into step fields. Makes hard: sql/schema.sql, audit_store.rs.
- In the context of ticket creation, facing an async Jira call, `CreateTicket` steps are run by `daemon_audit` (await `create_assisted`, then `ctx.record_created(index, key)`); `run_step` returns an error if handed one. Makes hard: daemon_audit.rs.

## Constraints

- Pins are multiples of 1800 s and never below 1800 s.
- A scaled day totals exactly 28800 s (`TARGET_DAY_SECONDS`).
- Icelandic text is stored and shown as typed.

## Contract for T002 — Audit tables and store
USAGE      let a = audit_store::create_audit(conn, &new)?; let l = audit_store::list_audits(conn)?; let one = audit_store::get_audit(conn, a.id)?; audit_store::set_note(conn, fid, Some("put it on GENAI-2247"))?; audit_store::record_outcome(conn, fid, FindingStatus::Applied, Some(&result), None)?;
CONTRACT   rust/crates/worklog-core/src/audit_contract.rs — import from it.
NAMES      audit, finding, note, fingerprint (banned: review, item, suggestion, comment)
MODULE     audit_store.rs · may import: audit_contract, rusqlite, anyhow, chrono · exports: create_audit, list_audits, get_audit, set_note, record_outcome
CALLS      create_audit(&Connection,&NewAudit)->Result<Audit> · list_audits(&Connection)->Result<Vec<AuditListItem>> (newest first) · get_audit(&Connection,i64)->Result<Option<Audit>> · set_note(&Connection,i64,Option<&str>)->Result<Option<Finding>> (blank → NULL) · record_outcome(&Connection,i64,FindingStatus,Option<&ApplyResult>,Option<&str>)->Result<()>
LIMITS     validate in create_audit: check ∈ CHECK_IDS; SplitHead/SplitTail/Created refs point to an earlier step of the right kind; else Err (route maps to 400)
THE FIVE   (1) NEVER invent an error type, field name or result shape that already exists in the contract — copy the literal declaration. (2) NEVER type a boundary function's parameter as the narrow type; the narrow type is only ever the RETURN of a fallible function. (3) NEVER add a mode, flag or extra required parameter to a shared abstraction the design handed you — duplicate it inside your task and say so. (4) NEVER refactor or rename outside the task's `files:` list — a change to an unlisted file is a defect. (5) NEVER abbreviate inside an identifier. Spell the word.

## Contract for T006 — Apply engine
USAGE      if audit_apply::is_stale(conn, &f.expect)? { record stale } let mut ctx = ApplyCtx::default(); for (i, s) in f.steps.iter().enumerate() { match s { Step::CreateTicket{..} => ctx.record_created(i, key), _ => audit_apply::run_step(conn, &mut ctx, i, s, &item.scale_tickets)? } } ctx.result
CONTRACT   rust/crates/worklog-core/src/audit_contract.rs — import from it.
MODULE     audit_apply.rs · may import: audit_contract, block_service, tempo_lines, tempo_line_contract · exports: is_stale, scale_pins, ApplyCtx, run_step
CALLS      is_stale(&Connection,&[BlockFingerprint])->Result<bool> · scale_pins(current:&[(String,i64)], ticked:&[String], target:i64)->Result<Vec<(String,i64)>, &'static str> (Err REASON_NO_TICKETS / REASON_DAY_FULL) · ApplyCtx{ pub result: ApplyResult, .. } with record_created(&mut self,usize,String) · run_step(&Connection,&mut ApplyCtx,usize,&Step,&[String])->Result<()>
LIMITS     scale (spec FR-11 + Journey 3 worked example): extra = target − sum of the day's TempoLine.effective_seconds; weights = ticked tickets' current effective seconds (all 0 → equal); share = floor(extra×w/Σw to 1800); leftover to the largest ticked; returned pin = current + share (a new total, not a delta). Empty ticked → Err(REASON_NO_TICKETS); extra ≤ 0 → Err(REASON_DAY_FULL). Both leave the finding open with that error.
THE FIVE   (same five as T002)

## Contract for T003 — Audit daemon routes
USAGE      curl -X POST :9323/audit/runs -d @audit.json → Audit · GET /audit/runs → [AuditListItem] · GET /audit/runs/7 → Audit · POST /audit/findings/31/note {"note":"…"} → Finding
CALLS      handlers in daemon_audit.rs, wired in daemon.rs with ROUTE_* consts (axum path syntax as in daemon.rs)
THE FIVE   (same five as T002)

## Contract for T007 — Apply route
USAGE      POST /audit/runs/7/apply {"items":[{"finding_id":31,"scale_tickets":["GENAI-2205"]}]} → Audit (200 even when findings fail)
CALLS      one apply per audit at a time: a per-audit in-flight set on Shared (or a Mutex<HashSet<i64>> in daemon_audit), a second call → ApiError::Conflict (409); findings in day order then id; per item: skip unless status open and note is None (FR-18); is_stale → record_outcome(Stale, REASON_STALE); CreateTicket via daemon_assist::create_assisted (assignee default, guessed None, clues []); other steps via with_conn(run_step); first Err → record_outcome(Failed, Some(&ctx.result), Some(err))
THE FIVE   (same five as T002)

## Contract for T005 — Audit pages (read + notes)
USAGE      /audit lists audits; /audit/7 shows findings by day with check, title, evidence, steps in plain words, status chip and a note box that saves on blur via saveAuditNote(findingId, note)
CONTRACT   web/lib/audit_contract.ts — import from it.
CALLS      lib/daemonAudit.ts: fetchAudits(), fetchAudit(id), saveAuditNote(id, note) — call() from lib/daemon.ts; app/actions-audit.ts wraps them like actions-note-block.ts
THE FIVE   (same five as T002)

## Contract for T008 — Apply on the page
USAGE      every open finding with steps has a ticked box; noted findings show "has note — handled in chat" and no box; scale_day findings list candidates as tick boxes; "Apply approved" calls applyAudit(id, items) and re-renders the returned Audit
CALLS      lib/daemonAudit.ts: applyAudit(id, ApplyBody) (add the route to daemonTimeout.ts at 120 s)
THE FIVE   (same five as T002)
