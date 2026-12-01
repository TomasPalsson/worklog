# Spec: OpenCode collector

**Created**: 2026-12-01 · **Route**: dispatch

## TL;DR

> Read this block. If it answers your question, stop here.

**Problem**: Work done in OpenCode never reaches worklog. On 2026-11-30 the Owner spent most of the afternoon in OpenCode on the VÍS assessment, and worklog showed none of it, so the audit had to dig it out by hand.

**Solution**: `worklog collect` also reads OpenCode's local history, so OpenCode prompts and busy minutes become events and show up in blocks just like Claude Code sessions.

**Who it's for**: the Owner, who fills a timesheet from worklog blocks.

**MVP cut line**: everything tagged `MUST` in §4.1 ships. `SHOULD` is v1.1. `MAY` is backlog.

**Key decision**: OpenCode activity is stored under the same event kinds as Claude Code (owner prompt, AI working minute), told apart only by an `opencode:` id prefix, so every downstream consumer works with no change.

## 1. Context

### 1.1 Problem statement

worklog has collectors for Claude Code, shell, git, GitHub, Jira, Slack and calendar, but none for OpenCode. OpenCode keeps its history in a local database. Any day spent mostly in OpenCode looks empty or wrongly short, and the Owner under-logs billable customer work.

**Current workaround**: the assistant reads the OpenCode database by hand during an audit and adds blocks manually.

### 1.2 Roles

| Role | What they do | Key characteristic |
|------|--------------|--------------------|
| Owner | runs worklog, reviews blocks, syncs Tempo | uses both Claude Code and OpenCode daily |

**Primary actor**: Owner.
**Hidden stakeholders**: the scheduled collect job (launchd), which runs `worklog collect` unattended.

## 2. Scope

### 2.1 In scope

- Read OpenCode's local history read-only for a date window.
- One owner-prompt event per message the Owner typed in a top-level OpenCode chat.
- One AI-working event per busy minute of a chat, including its helper (sub-agent) chats, attributed to the top-level chat's folder.
- A `worklog collect opencode` target, also run by `worklog collect` (all).

### 2.2 Non-goals

> Binding. A change here is an amendment, not an interpretation.

- The legacy OpenCode tables (`session`, `message`) that stopped on 2026-10-29.
- Automatic backfill of past months (the Owner can run `worklog collect opencode --since <date>`).
- Any change to the web UI, stats labels, or a distinct "opencode" event kind.
- Writing to the OpenCode database in any way.

### 2.3 Ask first

- new runtime dependency
- CI/workflow config
- schema migration

## 3. Journeys

### Journey 1 — Collect OpenCode work (Owner)

| Path | Given | When | Then |
|------|-------|------|------|
| Happy | OpenCode history has prompts on a day | Owner runs `worklog collect opencode --since <day>` | the report counts events written; the day's blocks include that work with the chat's folder |
| Error | the OpenCode database file does not exist | collect runs | it reports 0 events and succeeds; other sources still run |
| Error | the database exists but is unreadable or has an unexpected shape | collect runs | that source reports a fetch error; other sources still run; health records the failure |
| Edge | collect runs twice over the same window | second run | no duplicate events |
| Edge | a helper chat sends a prompt | collect runs | no owner-prompt event for it; its busy minutes count toward the parent chat |

## 4. Requirements

### 4.1 Functional requirements

| ID | Priority | Requirement | Acceptance |
|----|----------|-------------|------------|
| FR-01 | MUST | Running collect twice over the same window MUST NOT create duplicate events | event count unchanged after a second run |
| FR-02 | MUST | Each message the Owner typed in a top-level chat MUST become one owner-prompt event at its timestamp, with the chat's folder | fixture chat with 2 typed messages → 2 events, folder set |
| FR-03 | MUST | Messages in helper chats MUST NOT become owner-prompt events | fixture helper-chat message → 0 prompt events |
| FR-04 | MUST | Each minute with assistant activity in a chat or its helper chats MUST become one AI-working event on the top-level chat's folder | fixture: 3 assistant messages in 2 minutes (one in a helper) → 2 events, parent folder |
| FR-05 | MUST | Only activity inside the requested window MUST be collected | a message one second before `since` and one exactly at `until` → no events |
| FR-06 | MUST | Prompt text MUST be secret-scrubbed and capped at 2 KB before it is stored | fixture with a fake key → stored text has it redacted |
| FR-07 | MUST | A missing OpenCode database MUST report 0 events and succeed | collect against a non-existent path → Ok, 0 |
| FR-08 | MUST | The collector MUST open the database read-only | the fixture file's bytes are unchanged after a run |
| FR-09 | MUST | `worklog collect opencode` and `worklog collect` (all) MUST run the collector | CLI target-list test includes it |
| FR-10 | MUST | A failed read MUST record the source's collect health as failed | health row for `opencode` after a forced error |

## 5. Non-functional requirements

| Dimension | Number | How it is measured |
|-----------|--------|--------------------|
| Run time | < 2 s for one day on the Owner's real database (≈3,700 messages total) | `time worklog collect opencode --since 2026-11-30` |
| Stored prompt size | ≤ 2 KB per prompt | unit test on a 10 KB prompt |

## 6. Launch criteria

- [ ] Every MUST in §4.1 has a passing test
- [ ] The missing-database and bad-shape paths are exercised
- [ ] The §5 run time is measured on the real database
- [ ] External check: `cargo clippy --all-targets --all-features -- -D warnings` — type and lint errors the tests cannot argue with
- [ ] Test seam(s): a small fixture SQLite file built in the test — catches: parsing, filtering, dedupe / misses: OpenCode changing its schema later
- [ ] Real check: after collect, 2026-11-30 shows ≈30 prompt events and ≈99 AI-working minutes from OpenCode, and a block in `~/Work/AWS_AI_assessment` around 12:28–13:52

## 7. Assumptions

| # | Assumption | Confidence | Blast radius if wrong |
|---|------------|-----------|-----------------------|
| A1 | Data lives in `~/.local/share/opencode/opencode.db`, tables `session_v2` (id, parent_id, directory) and `session_message` (id, session_id, type, time_created ms epoch, data JSON with `text` on `user` rows) | High (observed 2026-12-01) | collector finds nothing; fix the query |
| A2 | `type = 'user'` rows in a chat with no `parent_id` are what the Owner typed; `synthetic`, `system`, `compaction`, `idle` rows are not | Med | a few extra or missing prompts |
| A3 | Helper chats can nest; the top-level chat is found by following `parent_id` to the root | Med | busy minutes on the wrong folder |
| A4 | Reusing the Claude event kinds is acceptable: stats count OpenCode prompts as Claude prompts | High (Owner accepted) | stats slightly overstate Claude |
| A5 | The scheduled job runs `worklog collect` (all), so adding the source to "all" schedules it | High | collector only runs by hand |
| A6 | Event identity: prompt → source `claude_turn`, source_id `opencode:<session_message.id>`; busy minute → source `claude_work`, source_id `opencode:<root session id>:m<unix minute>`. Built like `claude_transcripts.rs` does (prompt: title `prompt`, `session_id` = root id, `raw_json` = `RawRecord::ClaudePrompt`; minute: title `claude working`, `details` None). Health and CLI name: `opencode` | High | duplicates or downstream misreads |
| A7 | Busy minute = any `type = 'assistant'` row, its `time_created` floored to the UTC minute, one event per (root chat, minute), timestamp = first row in that minute | Med | slightly different minute counts |
| A8 | Window is `since ≤ ts < until` on each row's own UTC time (the same as `claude_transcripts::line_key`); minutes are bucketed after filtering | High | edge rows off by one |
| A9 | Path: `$HOME/.local/share/opencode/opencode.db`; `collect_with(conn, db_path, since, until)` takes an explicit path for tests. No env override | High | none for the Owner |
| A10 | `project_path` = the root chat's `directory` passed through as-is (empty → None); `repo::upsert_event` already applies the ignore list | High | ignored folders leak if wrong |
| A11 | A missing table or column, or a failed open, is an error (health failed). A row with malformed or textless JSON is skipped. A dangling `parent_id` makes that chat its own root; following parents stops after 16 hops | Med | one bad row hides a day |
| A12 | Scrub with `scrub::scrub_secrets`, then cap at 2048 bytes on a UTF-8 char boundary | High | a panic on Icelandic text |

## 8. Open questions

None.

## Appendix A — Glossary

| Term | Means |
|------|-------|
| Top-level chat | an OpenCode session with no parent; the Owner types into it |
| Helper chat | an OpenCode session started by another session (has `parent_id`) |
| Owner-prompt event | the event kind Claude Code prompts already use (`claude_turn`) |
| AI-working event | the event kind for a busy minute (`claude_work`) |
