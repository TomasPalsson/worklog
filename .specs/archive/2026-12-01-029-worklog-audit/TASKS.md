# Tasks — Worklog audit
Approved: 2026-11-30 by user
Verified: 2026-12-01 by user
Spec: spec.md · Design: design.md · Base: 1ae3a14 · Route: dispatch · Test: `cargo test --manifest-path rust/Cargo.toml && cd web && bun test`

## Behaviors
| ID | Given / When / Then | Task | Proven by | Key |
|----|---------------------|------|-----------|-----|
| FR-01 (P0) | Given a synced block in a finding, when the finding is applied, then its Tempo id is unchanged and nothing is sent to Tempo | T006, T007 | apply_keeps_tempo_id, apply_route_never_syncs | audit/never-touches-tempo |
| FR-02 (P0) | Given an assistant-written audit, when it is stored, then reading it back returns the same period, summary and findings | T002, T003 | create_then_get_round_trips, post_audit_returns_id | audit/store |
| FR-03 (P0) | Given two stored audits, when the list is read, then both show newest first | T002, T005 | list_newest_first, audit_list_renders | audit/history |
| FR-04 (P0) | Given a stored audit, when the Owner opens it, then findings show by day with check, evidence and steps in plain words | T005 | audit_run_renders_by_day | audit/page-shows |
| FR-05 (P0) | Given a finding, when the Owner writes a note and reloads, then the note is still there | T002, T003, T005 | set_note_persists, note_saves_on_blur | audit/note |
| FR-06 (P0) | Given open findings, when the Owner presses "Apply approved" with one box unticked, then only the ticked ones apply | T008 | apply_sends_ticked_only | audit/approve-all |
| FR-07 (P0) | Given a finding with a note, when apply runs, then it is not applied and stays open | T007, T008 | noted_finding_skipped | audit/note-blocks-apply |
| FR-08 (P0) | Given a finding whose block changed, when apply runs, then nothing in it applies and it shows stale | T006, T007 | stale_block_refused | audit/stale |
| FR-09 (P0) | Given a finding whose second step fails, when apply runs, then it shows failed with the error, keeps step 1's result, and other findings apply | T006, T007 | failing_step_stops_finding_only | audit/partial-failure |
| FR-10 (P0) | Given a split-then-assign-tail finding, when applied, then the tail is the block assigned | T006, T007 | split_tail_ref_resolves | audit/split-ref |
| FR-17 (P0) | Given a create-then-assign finding, when applied, then the new ticket is the one assigned | T006, T007 | created_ticket_ref_resolves | audit/created-ticket-ref |
| FR-18 (P0) | Given an applied finding, when apply runs again, then nothing changes | T007 | second_apply_changes_nothing | audit/apply-once |
| FR-19 (P0) | Given an apply running for an audit, when a second apply of it arrives, then it is refused | T007 | concurrent_apply_refused | audit/one-apply-at-a-time |
| FR-20 (P0) | Given an audit with an unknown check id or a forward step reference, when stored, then it is refused whole with the reason | T002, T003 | bad_audit_refused | audit/store-validates |
| FR-11 (P0) | Given a 5,5h day with A 2h and B 1h ticked, when the scale finding applies, then pins total 8h in half hours | T006, T008 | scale_pins_to_8h, scale_ticks_sent | audit/scale-day |
| FR-12 (P0) | Given findings with notes, when the assistant reads the audit, then it sees each note and status | T004 | audit_show_notes | audit/read-back |
| FR-13 (P0) | Given the skill, when the Owner says "check last week" or "check November", then it routes to the audit procedure with month = 20th–19th | T009 | skill_routes_audit_phrases | audit/skill-routing |
| FR-14 (P0) | Given the audit reference, when read, then it names all 21 check ids and the sources | T009 | audit_reference_lists_checks | audit/skill-checks |
| FR-15 (P1) | Given an audit summary, when the run page shows, then billable % per day and for the period show against 70% | T005 | billable_pct_renders | audit/billable-pct |
| FR-16 (P1) | Given an applied finding, when the page re-renders, then its done lines, new keys and new block ids show | T008 | applied_result_renders | audit/applied-result |

| FR-21 (P0) | Given a finding, when the run page shows it, then a plain "what's wrong" line comes first, set apart | T010 | problem_line_first | audit/problem-line |
| FR-22 (P0) | Given a finding touching block 42183, when shown, then its time, length, folder, ticket + title + status, text, sources, Tempo state and personal flag show | T010 | block_detail_rows | audit/block-detail |
| FR-23 (P0) | Given assign and split steps, when shown, then the old ticket is struck through beside the new one, and a split shows both new lengths | T010 | before_after_diff | audit/before-after |
| FR-24 (P0) | Given a Done-before ticket or a title sharing no word with the text/folder, when shown, then the block is marked | T010 | mismatch_marks | audit/mismatch-marks |
| FR-25 (P0) | Given a block row, when shown, then it links to that block in the day view | T010 | open_day_link | audit/open-day |
| FR-26 (P0) | Given a line_text step, when applied, then the ticket's line text for that day is the new text | T011 | line_text_sets_text | audit/line-text |
| FR-27 (P0) | Given a line_text step whose `was` differs from the current text, when applied, then the finding is stale and the text is unchanged | T011 | line_text_stale | audit/line-text-stale |
| FR-28 (P0) | Given a line_text finding, when shown, then a Before/After row shows the old text struck and the new text highlighted | T011 | line_text_before_after | audit/line-text-table |
| FR-29 (P0) | Given an open finding with a note, when the assistant replaces it, then the page shows the new steps and the same note | T012 | update_finding_keeps_note | audit/update-finding |
| FR-30 (P0) | Given an applied finding, when the assistant tries to replace it, then it is refused with the reason and unchanged | T012 | update_applied_refused | audit/update-refused |
| FR-31 (P0) | Given an absence ticket, when 7,85 h is pinned, then it is stored; a work ticket with 7,85 h is refused | T013 | pin_hours_takes_exact_hours_only_on_absence_tickets | lines/absence-exact |
| FR-32 (P0) | Given a v21 database with line texts and pins, when it migrates, then every row is kept and the new rule applies | T013 | migrate_v22_keeps_tempo_line_rows | lines/absence-migration |
## Review focus
Step references to earlier steps (split halves, created tickets) and stale fingerprints — T002, T006, T007
Icelandic text (þ, ð, æ) in notes, evidence and descriptions — T002, T005

## Phase 1 — An audit can be stored, seen and noted
Goal: the skill routes "check last week" to the audit procedure, which stores an audit through `worklog audit create`; the Owner sees it on the Audit page and writes notes that persist and the assistant reads back.
Independent test: `cargo test --manifest-path rust/Cargo.toml audit skill && cd web && bun test components/AuditRun.test.tsx app/actions-audit.test.ts` — the skill names the audit command, an audit created through the CLI path is served by the daemon, renders on the page, and a note round-trips back to `worklog audit show --notes`.
- [x] T000 Baseline tests at Base into verify/baseline-tests.txt — files: .specs/029-worklog-audit/verify/baseline-tests.txt — verify: `test -s .specs/029-worklog-audit/verify/baseline-tests.txt` — done: 9b84111
- [x] T001 Contract files in place — files: rust/crates/worklog-core/src/audit_contract.rs, rust/crates/worklog-core/src/lib.rs, web/lib/audit_contract.ts — verify: `cargo check --manifest-path rust/Cargo.toml && cd web && bun run typecheck` — after: T000 — done: b4669cc
- [x] T002 Audit tables and store (FR-02, FR-03, FR-05, FR-20) — files: rust/crates/worklog-core/sql/schema.sql, rust/crates/worklog-core/src/db.rs, rust/crates/worklog-core/src/audit_store.rs, rust/crates/worklog-core/src/audit_store_test.rs, rust/crates/worklog-core/src/lib.rs — verify: `cargo test --manifest-path rust/Cargo.toml -p worklog-core audit_store` — follow: rust/crates/worklog-core/src/tempo_lines.rs — after: T001 — done: 6869527
- [x] T003 Audit daemon routes: create, list, get, note (FR-02, FR-05) — files: rust/crates/worklog-core/src/daemon_audit.rs, rust/crates/worklog-core/src/daemon_audit_test.rs, rust/crates/worklog-core/src/daemon.rs — verify: `cargo test --manifest-path rust/Cargo.toml -p worklog-core daemon_audit` — follow: rust/crates/worklog-core/src/daemon_note_block.rs — after: T002 — done: 7108bd4
- [x] T004 [P] `worklog audit create --file`, `list`, `show [--notes]` (FR-12) — files: rust/crates/worklog-cli/src/audit_cmd.rs, rust/crates/worklog-cli/src/cli.rs, rust/crates/worklog-cli/src/lib.rs — verify: `cargo test --manifest-path rust/Cargo.toml -p worklog-cli audit` — follow: rust/crates/worklog-cli/src/ticket_cmd.rs — after: T003 — done: d1c2162
- [x] T005 [P] Audit list and run pages with notes (FR-03, FR-04, FR-05, FR-15) — files: web/lib/daemonAudit.ts, web/app/actions-audit.ts, web/app/actions-audit.test.ts, web/app/audit/page.tsx, web/app/audit/layout.tsx, web/app/audit/audit.css, web/app/audit/[id]/page.tsx, web/components/AuditList.tsx, web/components/AuditRun.tsx, web/components/AuditRun.test.tsx, web/components/AppNav.tsx — verify: `cd web && bun test components/AuditRun.test.tsx app/actions-audit.test.ts && bun run typecheck` — follow: web/app/unbilled/page.tsx — after: T003 — done: d055c01

- [x] T009 Audit reference and routing in the worklog skill (FR-13, FR-14) — files: skills/worklog/references/audit.md, skills/worklog/SKILL.md, rust/crates/worklog-core/src/skill.rs — verify: `cargo test --manifest-path rust/Cargo.toml -p worklog-core skill` — after: T004 — done: 4e8c03f

## Phase 2 — Approved findings apply from the page
Goal: the Owner approves the list on the page and worklog applies each finding's steps, with stale and failure handling, chained steps and the 8h scale.
Independent test: `cargo test --manifest-path rust/Cargo.toml audit_apply daemon_audit && cd web && bun test components/AuditRun.test.tsx` — a posted audit is applied through the route and the page shows applied, failed and stale findings.
- [x] T006 Apply engine: stale check, steps, references, 8h scale (FR-01, FR-08, FR-09, FR-10, FR-11, FR-17) — files: rust/crates/worklog-core/src/audit_apply.rs, rust/crates/worklog-core/src/audit_apply_test.rs, rust/crates/worklog-core/src/lib.rs — verify: `cargo test --manifest-path rust/Cargo.toml -p worklog-core audit_apply` — follow: rust/crates/worklog-core/src/block_service.rs — after: T002 — done: f5b20da
- [x] T007 Apply route with ticket creation (FR-01, FR-07, FR-08, FR-09, FR-10, FR-17, FR-18, FR-19) — files: rust/crates/worklog-core/src/daemon_audit.rs, rust/crates/worklog-core/src/daemon_audit_test.rs — verify: `cargo test --manifest-path rust/Cargo.toml -p worklog-core daemon_audit` — no_claim: Jira create is faked in tests; the real Jira call is not exercised — after: T003, T006 — done: 48224b4
- [x] T008 Approve-all, opt-out, scale ticks and results on the page (FR-06, FR-07, FR-11, FR-16) — files: web/components/AuditRun.tsx, web/components/AuditRun.test.tsx, web/lib/daemonAudit.ts, web/app/actions-audit.ts, web/app/actions-audit.test.ts, web/lib/daemonTimeout.ts — verify: `cd web && bun test components/AuditRun.test.tsx app/actions-audit.test.ts && bun run typecheck` — after: T005, T007 — done: 5c17c42

- [x] T010 Finding detail: problem line, block table, before → after, mismatch marks, open-day link, plus carried T005 fixes (FR-21, FR-22, FR-23, FR-24, FR-25) — files: web/components/AuditRun.tsx, web/components/AuditRun.test.tsx, web/components/AuditBlocks.tsx, web/components/AuditBlocks.test.tsx, web/components/AuditList.tsx, web/app/audit/[id]/page.tsx, web/app/audit/audit.css, web/lib/daemonAudit.ts — verify: `cd web && bun test components/AuditRun.test.tsx components/AuditBlocks.test.tsx app/actions-audit.test.ts && bun run typecheck` — follow: web/components/BlockDetails.tsx — after: T008 — done: 8cd7c4b
- [x] T011 Line-text step end to end: store validation, apply with stale check, Before/After row, confirm sentence, skill reference (FR-26, FR-27, FR-28) — files: rust/crates/worklog-core/src/audit_contract.rs, rust/crates/worklog-core/src/audit_store.rs, rust/crates/worklog-core/src/audit_store_test.rs, rust/crates/worklog-core/src/audit_apply.rs, rust/crates/worklog-core/src/audit_apply_test.rs, rust/crates/worklog-core/src/daemon_audit_test.rs, web/lib/audit_contract.ts, web/lib/auditTable.ts, web/lib/daemonAudit.ts, web/lib/auditDetails.ts, web/components/AuditBlocks.tsx, web/components/AuditBlocks.test.tsx, web/components/auditWords.ts, web/components/AuditRun.test.tsx, skills/worklog/references/audit.md, rust/crates/worklog-core/src/skill.rs — verify: `cargo test --manifest-path rust/Cargo.toml -p worklog-core audit && cd web && bun test components/AuditBlocks.test.tsx components/AuditRun.test.tsx && bun run typecheck` — follow: rust/crates/worklog-core/src/tempo_lines.rs — after: T010 — done: 1bf5173
- [x] CHK010 human-verify a real audit of 20 Nov 2026: ask in chat, open the Audit page, apply, check the day — files: skills/worklog/references/audit.md — verify: human: Owner says the page showed the findings and applying them changed the day as proposed — after: T008, T009, T010, T011 — done: 1bf5173 by user


- [x] T012 Replace an open finding in place: store fn + validation, PUT /audit/findings/:id route, `worklog audit update --finding N --file`, skill rule (FR-29, FR-30) — files: rust/crates/worklog-core/src/audit_contract.rs, rust/crates/worklog-core/src/audit_store.rs, rust/crates/worklog-core/src/audit_store_test.rs, rust/crates/worklog-core/src/daemon_audit.rs, rust/crates/worklog-core/src/daemon_audit_test.rs, rust/crates/worklog-core/src/daemon.rs, rust/crates/worklog-cli/src/audit_cmd.rs, web/lib/audit_contract.ts, skills/worklog/references/audit.md, rust/crates/worklog-core/src/skill.rs — verify: `cargo test --manifest-path rust/Cargo.toml -p worklog-core audit && cargo test --manifest-path rust/Cargo.toml -p worklog-cli audit` — follow: rust/crates/worklog-core/src/daemon_audit.rs — after: T011 — done: 51287f4
- [x] T013 Absence tickets take exact hours: table CHECK relaxed by a v22 migration, check_hours exception (FR-31, FR-32) — files: rust/crates/worklog-core/sql/schema.sql, rust/crates/worklog-core/src/db.rs, rust/crates/worklog-core/src/db_test.rs, rust/crates/worklog-core/src/tempo_lines.rs, rust/crates/worklog-core/src/tempo_lines_test.rs — verify: `cargo test --manifest-path rust/Cargo.toml -p worklog-core tempo_lines && cargo test --manifest-path rust/Cargo.toml -p worklog-core db::` — follow: rust/crates/worklog-core/src/db.rs — after: T012 — done: d4a98c7
## Gates
- [x] G001 project gates clean — files: . — verify: `flow check --fix --since 1ae3a14` — done: d5b3fb5
- [x] G002 branch review clean — files: . — verify: `flow pass` — done: d5b3fb5
- [x] G003 verification evidence exists — files: . — verify: `test -s verify/` — done: d5b3fb5
