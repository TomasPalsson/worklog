---
name: audit
description: Audit procedure — check a day, week or billing period of blocks and Tempo lines, store findings with `worklog audit create`, read the Owner's notes back.
---

# Audit

The Owner says "check last week", "check November", "check yesterday". You find what is wrong, store it as an audit, and the Owner approves it on the Audit page of the web UI. You never apply anything and never write to Tempo or Jira from here.

## Period

- "last week" = Monday to Sunday of the previous week (`kind: week`). A day or date = `kind: day`.
- A month is the billing period 20th to 19th, named after the month it ends in: "check November" = 20 Oct to 19 Nov (`kind: billing_period`). Resolve to `YYYY-MM-DD` with `date` before anything else.

## Procedure

An audit never runs collect, infer, estimate or sync, and never uses `worklog day` (it re-runs infer and can reset dirty edits). Reading is read-only.

1. Read each day of the period: `worklog --json block list --day <D>` or `curl -s http://127.0.0.1:9323/days/<D>` (blocks, tickets, text, Tempo lines and pins), and `worklog --json summary --day <D>`.
2. Dig the sources below for each day, run the 21 checks, and write one finding per problem per day.
3. Write the audit JSON to a temp file and store it: `worklog audit create --file <path>` (prints the audit id). A bad check id or a step pointing at a later or wrong-kind step refuses the whole audit with the reason; fix and retry.
4. Tell the Owner the id and to open the Audit page. Do not apply.
5. On "look at the notes": run `worklog audit show --notes` (add the id for an older audit). A noted finding stays open and is never applied by the page. Redo each noted fix in chat like a normal edit (`worklog block assign/split/duration/describe/personal`, `worklog ticket hours`, `worklog ticket create`), showing old -> new and asking before each write. Store a new audit only if the Owner asks.
6. A small correction to a finding that is still open (e.g. the wording of a proposed text): write that one finding's JSON (`day`, `check`, `title`, `evidence`, `steps`, `expect`) to a temp file and run `worklog audit update --finding <id> --file <path>`; it replaces the finding in place and keeps the Owner's note. Do not store a new audit for it. Use `worklog audit create` only for a new period or when the finding is no longer open (applied, failed or stale refuses with the reason).

## Sources

- worklog events: the SQLite DB (`worklog db path`), table `events` (source, project_path, session_id, started_at). Read with `sqlite3 -readonly`.
- Claude Code transcripts: `~/.claude/projects/*/<session_id>.jsonl`. User prompts are lines with `type` "user" and string content; join on the events' `session_id`.
- OpenCode: `~/.local/share/opencode/opencode.db`, tables `session_v2` and `session_message`; `time_created` is epoch milliseconds.
- git: `git log` and reflog in `~/Work/<repo>`; GitHub PRs with `gh pr list` / `gh pr view`.
- Jira: `worklog --json ticket get KEY`, `worklog ticket find "<text>"` (summary, status, estimate, closed date, account).
- calendar: Google Calendar events and absences in the day's events.
- Slack: via the Slack MCP server, read-only.
- Ignored folders: `worklog tag list` (e.g. `~/Work/vitinn-ui/**`). Events from before an ignore rule still sit in old blocks: flag them as `ignored_folder_leak` and propose personal + split.

## Hours rules

- Hours are half-hour units, minimum 0,5h.
- A workday under 8h gets a `scale_day` finding (the Owner ticks the tickets).
- Billable target is 70%, judged by the ticket's Tempo account: customer accounts and "Útseld vinna" are billable; `APRO-*` and [O]/[S]/[P]/[T] are not. Mirres is not reachable. Put the per-day numbers in `summary`.
- Customer text is Icelandic and shown as typed.
- Never mention an ignored project (`worklog tag list`, e.g. Vitinn UI) in any text you write, in proposed texts or in what you tell the Owner; its work is not on the timesheet.

## The 21 checks

| id | Flags | Threshold / rule | Steps |
|----|-------|------------------|-------|
| `wrong_ticket` | work on a ticket about something else | session/commit topic differs from ticket summary | assign, create ticket |
| `text_mismatch` | line text does not match ticket or work | text names work the evidence does not show | line_text |
| `ignored_folder_leak` | work from an ignored folder on the timesheet | block whose events are mostly from an ignored folder | personal, split |
| `day_not_8h` | workday whose Tempo lines are not 8h | not 8h on Mon-Fri | scale day |
| `big_unassigned` | work block with no ticket | 60 min or more | assign, split |
| `mixed_block` | one block holding several jobs | 2 or more projects/sessions, each 15 min or more | split, assign |
| `weird_text` | broken, vague or ticket-title-copy text | judgement; quote it | line_text |
| `other_customer_text` | text naming a different customer than the ticket's | any other customer name | line_text, assign |
| `short_text` | text too short for an invoice | one word or fewer than 10 letters | line_text |
| `internal_leak_text` | internal words in customer text | "Claude", tool names, chat paste, emoji, secrets, or the name of an ignored project (e.g. "Vitinn UI") | line_text |
| `not_icelandic` | text not in Icelandic | judgement | line_text |
| `done_ticket` | hours on a ticket closed earlier | Done 1 day or more before the work | assign, create ticket |
| `account_folder_mismatch` | ticket's customer differs from the folder's customer | customer names differ | assign |
| `over_estimate` | ticket far over its estimate | over 150% of estimate | none (info) |
| `odd_hours` | weekend or night work | Sat/Sun, or 22:00-06:00 | none (info), personal |
| `double_counted` | same minutes on two tickets | overlap 15 min or more | duration, split |
| `pin_far_from_blocks` | a pin far from the blocks' time | differs by more than 1h | pin hours |
| `jira_time_elsewhere` | Jira has time from outside worklog | Jira time above worklog's synced time | none (info) |
| `absence_rule` | absence plus work over 7,85h | absence + work above 7,85h | pin hours |
| `billable_room` | APRÓ-internal time while customer work happened | overlap 30 min or more with customer evidence | assign, pin hours |
| `personal_misclassified` | personal block that looks like work, or the reverse | folder/ticket says the opposite | personal |

## Audit JSON

```json
{
  "period": {"kind": "billing_period", "start": "2026-10-20", "end": "2026-11-19"},
  "summary": [{"day": "2026-11-20", "work_seconds": 28800, "tempo_seconds": 27000, "billable_seconds": 21600}],
  "findings": [{
    "day": "2026-11-20", "check": "big_unassigned",
    "title": "One plain sentence saying what is wrong",
    "evidence": ["Claude session 11:23-12:49 genai-infra: SharePoint fix"],
    "steps": [{"kind": "assign", "block": {"ref": "id", "id": 42183}, "ticket": {"ref": "key", "key": "GENAI-2205"}}],
    "expect": [{"block_id": 42183, "started_at": "<exact as read>", "ended_at": "<exact as read>", "jira_issue": null}]
  }]
}
```

- `summary`: one row per day, in seconds; the page shows billable % against the 70% target.
- `expect`: every block the finding touches, copied exactly. Apply marks the finding stale on any mismatch.
- `steps` (empty = information only), run in order, first failure stops the finding:
  - `assign` `{block, ticket|null}`, `split` `{block, first_minutes}`, `duration` `{block, minutes}`, `describe` `{block, description}`, `personal` `{block, is_personal}`
  - `pin_hours` `{day, ticket, seconds|null}`: seconds a multiple of 1800, at least 1800
  - `line_text` `{day, ticket, was, text}`: sets the day's Tempo text for one ticket. The six text checks (`text_mismatch`, `weird_text`, `other_customer_text`, `short_text`, `internal_leak_text`, `not_icelandic`) use it. Fill `was` exactly from the `text` field of `curl -s http://127.0.0.1:9323/tempo/lines/<D>` for that ticket (`null` when it is null); apply marks the finding stale when the text differs. A blank `text` goes back to the generated text. It only changes worklog, never Tempo
  - `create_ticket` `{summary, description, account_id}`
  - `scale_day` `{day, candidates: [keys]}`: the Owner ticks the tickets on the page; the total is 28800 s
  - block: `{"ref":"id","id":N}`, or `{"ref":"split_head","step":I}` / `{"ref":"split_tail","step":I}` for a half made by step I (0-based, earlier)
  - ticket: `{"ref":"key","key":"K-1"}` or `{"ref":"created","step":I}` for an earlier `create_ticket`
- No delete step: a block that should not be billed becomes personal.
- A split copies the old block's description to both parts: always add a `describe` step for every part that changes ticket, in Icelandic, from the evidence for that part.
- Never invent evidence. Information-only checks (`over_estimate`, `jira_time_elsewhere`, `odd_hours`) get empty `steps`.
