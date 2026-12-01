Verified: 2026-12-01 by user (pre-approved: /flow:next --finish)
Approved: 2026-12-01 by user
# Tasks — OpenCode collector
Spec: spec.md · Design: none · Base: 808f9d0 · Route: dispatch · Test: `cargo test --manifest-path rust/Cargo.toml`

## Behaviors
| ID | Given / When / Then | Task | Proven by | Key |
|----|---------------------|------|-----------|-----|
| FR-01 (P0) | Given a fixture history, when collect runs twice, then the event count is unchanged | T001 | opencode::tests::second_run_adds_no_events | opencode/idempotent |
| FR-02 (P0) | Given a top-level chat with 2 typed messages, when collect runs, then 2 claude_turn events exist with the chat's folder | T001 | opencode::tests::typed_messages_become_prompts | opencode/prompts |
| FR-03 (P0) | Given a helper chat with a user message, when collect runs, then no prompt event exists for it | T001 | opencode::tests::helper_prompts_are_skipped | opencode/helper-not-owner |
| FR-04 (P0) | Given 3 assistant messages over 2 minutes (one in a helper), when collect runs, then 2 claude_work events exist on the parent folder | T001 | opencode::tests::busy_minutes_roll_up_to_root | opencode/busy-minutes |
| FR-05 (P0) | Given a message one second before since and one exactly at until, when collect runs, then neither is stored | T001 | opencode::tests::window_is_respected | opencode/window |
| FR-06 (P0) | Given a prompt with a fake secret and 10 KB of text, when collect runs, then the stored text is scrubbed and ≤ 2 KB | T001 | opencode::tests::prompt_text_is_scrubbed_and_capped | opencode/scrub |
| FR-07 (P0) | Given no database file, when collect runs, then it returns Ok with 0 events | T001 | opencode::tests::missing_db_is_empty | opencode/missing-db |
| FR-08 (P0) | Given a fixture file, when collect runs, then the file's bytes are unchanged | T001 | opencode::tests::db_is_not_modified | opencode/read-only |
| FR-09 (P0) | Given `worklog collect` all or opencode, when the target list is computed, then it includes OpenCode | T002 | collect_all_includes_opencode | opencode/cli-target |
| FR-10 (P0) | Given an unreadable database, when collect runs, then collect health for opencode is recorded as failed | T001 | opencode::tests::bad_db_records_health | opencode/health |

## Review focus
Nested helper chats (parent of a parent) and messages exactly at the since/until edges — T001
Prompt text with Icelandic characters (þ, ð, æ) crossing the 2 KB cap at a char boundary — T001

## Phase 1 — OpenCode work shows up in worklog
Goal: `worklog collect opencode` (and plain `worklog collect`) reads OpenCode's local history and the day's blocks include that work.
Independent test: `cargo test --manifest-path rust/Cargo.toml opencode` — the collector reads a fixture database into events and the CLI target list runs it.
- [x] T000 Record the test suite at Base — files: .specs/030-opencode-collector/verify/baseline-tests.txt — verify: `test -s .specs/030-opencode-collector/verify/baseline-tests.txt` — done: 2875ef6
- [x] T001 OpenCode collector module with fixture tests (FR-01..FR-08, FR-10) — files: rust/crates/worklog-core/src/collectors/opencode.rs, rust/crates/worklog-core/src/collectors/opencode_test.rs, rust/crates/worklog-core/src/collectors/mod.rs — verify: `cargo test --manifest-path rust/Cargo.toml -p worklog-core opencode` — follow: rust/crates/worklog-core/src/collectors/claude_transcripts.rs — no_claim: fixture DB mirrors the observed schema; a future OpenCode schema change is not exercised — after: T000 — done: 761c47c
- [x] T002 Wire `opencode` into `worklog collect` (FR-09) — files: rust/crates/worklog-cli/src/cli.rs — verify: `cargo test --manifest-path rust/Cargo.toml -p worklog-cli collect` — after: T001 — done: 80ef85a
- [x] CHK001 human-verify on the real database — files: . — verify: human: after `worklog collect opencode --since 2026-11-30`, the 30 Nov day view shows an AWS_AI_assessment block around 12:28–13:52 — after: T002 — done: 22d7188 by user

## Gates
- [x] G001 project gates clean — files: . — verify: `flow check --fix --since 808f9d0` — done: d3f6656
- [x] G002 branch review clean — files: . — verify: `flow pass` — done: d3f6656
- [x] G003 verification evidence exists — files: . — verify: `test -s verify/` — done: d3f6656
