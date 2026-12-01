# Spec: Worklog audit

**Created**: 2026-11-24 · **Route**: dispatch

## TL;DR

> Read this block. If it answers your question, stop here.

**Problem**: The Owner's timesheet days are often wrong in ways only a slow manual dig finds: work on the wrong ticket, a ticket's text that does not match the work, an ignored project leaking in, days far from 8h, big blocks with no ticket. On 2026-11-24 fixing one day (20 Nov) took about 20 hand-made edits through chat.

**Solution**: The Owner asks the assistant to audit a day, week or billing period. The assistant digs through every trace, then stores one audit with exact proposed fixes. The Owner opens an Audit page, approves the list in one go (skipping any item, or leaving a note), and the page applies the approved fixes.

**Who it's for**: the Owner (one developer logging his own time) and the assistant that operates worklog for him.

**MVP cut line**: everything tagged `MUST` in §4.1 ships. `SHOULD` is v1.1. `MAY` is backlog.

**Key decision**: the assistant does all checking and judgement; worklog only stores audits and applies the exact steps the Owner approved.

## 1. Context

### 1.1 Problem statement

The Owner syncs worklog's blocks to Tempo himself. Before he can, each day needs checking against APRÓ's rules (8h a day, half-hour units, sound Icelandic text, the right customer). The evidence is spread over worklog, coding-assistant transcripts, git, GitHub, Jira and Slack. Today that check happens only when he asks for one day at a time, and every fix needs its own confirm.

**Current workaround**: ask the assistant in chat to dig through one day, confirm each edit one by one.

### 1.2 Roles

| Role | What they do | Key characteristic |
|------|--------------|--------------------|
| Owner | Asks for an audit, reviews it on the page, approves, writes notes, syncs to Tempo later | Wants one approval for the whole list |
| Assistant | Digs, checks the rules, stores the audit, reworks noted items in chat | Can't ask follow-ups mid-audit; writes only after approval |

**Primary actor**: Owner.
**Hidden stakeholders**: the customers who read the Tempo text on invoices; APRÓ's team lead who reviews billable hours.

## 2. Scope

### 2.1 In scope

- Storing an audit for a period (a day, a week Mon–Sun, or a billing period 20th–19th), with findings grouped by day
- Each finding carries its check name, evidence and an ordered list of exact fix steps
- A page that lists past audits and shows one audit with its findings
- One approval for all findings, with per-finding opt-out and a per-finding note
- Applying approved findings with no note, with a stale check and per-finding results
- A "scale day to 8h" finding where the Owner ticks which tickets get the extra time
- The assistant's audit procedure: the 21 checks, the sources, the period rules, and reading notes back

### 2.2 Non-goals

> Binding. A change here is an amendment, not an interpretation.

- No start button on the page and no scheduled audits; an audit starts only from chat
- No Tempo writes of any kind, and no Mirres access; the Owner syncs himself
- No checks implemented inside worklog; worklog never decides what is wrong
- No separate report file; the Audit page is the only output
- deferred: the calendar collector produced no events after 2026-11-13 (parked as its own issue)

### 2.3 Ask first

- new runtime dependency
- CI/workflow config
- schema migration (approved here for the two audit tables only)

## 3. Journeys

### Journey 1 — Audit and approve (Owner)

| Path | Given | When | Then |
|------|-------|------|------|
| Happy | an audit of 20 Nov with 12 findings, none with notes | the Owner presses "Apply approved" | all 12 show "applied"; the day's blocks and pins match the proposed steps |
| Error | a finding whose second step fails (e.g. ticket creation refused) | the Owner applies | that finding shows "failed" with the error and its first step's result; every other finding still applies |
| Edge | a finding whose block was rebuilt since the audit | the Owner applies | that finding shows "changed since audit, ask in chat" and nothing in it is applied |

### Journey 2 — Notes back to chat (Owner, Assistant)

| Path | Given | When | Then |
|------|-------|------|------|
| Happy | 3 findings with notes | the Owner says "look at the notes" | the assistant lists exactly those 3 with their notes and proposes reworked fixes in chat |
| Error | no findings with notes | the Owner says "look at the notes" | the assistant says there are no notes on the latest audit |
| Edge | a finding with a note and its approve box ticked | the Owner applies | it is not applied; it stays open with its note |

### Journey 3 — Scale a day to 8h (Owner)

| Path | Given | When | Then |
|------|-------|------|------|
| Happy | a day at 5,5h with tickets A (2h) and B (1h) ticked | the Owner applies | pins make the day 8h in half-hour steps, split by the tickets' current hours |
| Error | no ticket ticked | the Owner applies | the finding shows "pick at least one ticket" and is not applied |
| Edge | the day is already at or over 8h when applied | the Owner applies | the finding shows "day already at 8h" and changes nothing |

Worked example (FR-11): the day's Tempo lines total 5,5h: A 2h, B 1h, C 2,5h. Extra = 2,5h. A and B are ticked. Shares by current hours: A 2,5×2/3 = 1,67 → 1,5h, B 2,5×1/3 = 0,83 → 0,5h (each rounded down to a half hour); the 0,5h left goes to the largest ticked ticket, A. Pins: A 4h, B 1,5h. C is untouched. Day = 8h.

### Screen states

| Screen | Loading | Empty | Error | Success | Partial |
|--------|---------|-------|-------|---------|---------|
| Audit list | skeleton rows | "No audits yet. Ask in chat: check last week." | "worklog daemon not reachable" with retry | audits newest first: period, date, finding counts | n/a |
| Audit run | skeleton | "No findings — this period looks clean." | daemon error text | findings by day with status chips | some findings applied, some failed or stale, each labelled |

## 4. Requirements

### 4.1 Functional requirements

| ID | Priority | Requirement | Acceptance |
|----|----------|-------------|------------|
| FR-01 | MUST | Applying an audit MUST NOT send anything to Tempo or clear a block's Tempo id | test: apply on a synced block keeps its Tempo id; no Tempo client is reachable from apply |
| FR-02 | MUST | The Assistant MUST be able to store an audit (period, per-day summary, findings with evidence and steps) and get its id back | store then read returns the same audit |
| FR-03 | MUST | Old audits MUST be kept; the Owner MUST see them listed newest first | two stored audits both list, newest first |
| FR-04 | MUST | The Owner MUST see one audit's findings grouped by day, each with its check name, evidence, and each step as one sentence naming the block (id and time) or ticket it changes, e.g. "Move block 42183 (08:57–09:22) to GENAI-2205" | page test renders a stored audit |
| FR-05 | MUST | The Owner MUST be able to write a note on a finding, and the note MUST persist | note saved, reload shows it |
| FR-06 | MUST | The Owner MUST be able to approve all findings in one action, with any finding opted out | one action applies all ticked findings |
| FR-07 | MUST | A finding with a note MUST NOT be applied and MUST stay open; clearing the note on the page makes it applicable again | apply with a noted finding leaves it open, unchanged |
| FR-08 | MUST | Before its first step, a finding MUST be checked against every block it recorded (same id, start, end and ticket, exact match); any mismatch or missing block MUST leave it unapplied and marked stale | test with a changed block |
| FR-09 | MUST | When a step fails, that finding MUST stop, show the error and keep earlier step results; other findings MUST still apply | test with a failing middle step |
| FR-10 | MUST | A step MUST be able to target either half of a block split by an earlier step in the same finding | test: split then assign the tail |
| FR-17 | MUST | A step MUST be able to use a ticket created by an earlier step in the same finding | test: create then assign |
| FR-11 | MUST | A scale-day finding MUST pin the ticked tickets so the day's Tempo lines total 8h: the extra is shared by the ticked tickets' current hours, each share rounded down to a half hour, the rest to the largest (evenly when all are 0h); a pin is the ticket's new total for the day | test: the worked example under Journey 3 gives A 4h, B 1,5h |
| FR-18 | MUST | Only findings still open MUST apply; an applied, failed or stale finding MUST NOT apply again (rework happens in chat as a new audit) | test: second apply changes nothing |
| FR-19 | MUST | Findings in one apply MUST run one at a time in day order, then storage order; a second apply of the same audit while one runs MUST be refused | test: concurrent apply gets a refusal |
| FR-20 | MUST | Storing an audit with an unknown check id, or a step that refers to a later step or to a step of the wrong kind, MUST be refused whole with the reason | test: bad audit is refused, nothing stored |
| FR-12 | MUST | The Assistant MUST be able to read back an audit's findings with their notes and status | read shows notes and status |
| FR-13 | MUST | The Assistant MUST start an audit from phrases like "check last week" or "check November", taking a month as the billing period 20th–19th | skill test asserts the phrases and the period rule |
| FR-14 | MUST | The Assistant's procedure MUST list the 21 checks with their thresholds and the sources to dig | skill test asserts each check id |
| FR-15 | SHOULD | The Owner SHOULD see billable % per day and for the period against the 70% target | page shows the stored numbers |
| FR-16 | SHOULD | An applied finding SHOULD show its results (new ticket key, new block ids) | page shows them |

## 5. Non-functional requirements

| Dimension | Number | How it is measured |
|-----------|--------|--------------------|
| Run page load | < 2 s for 300 findings over 30 days | daemon test stores 300 findings; page fetch timed locally |
| Apply time | < 30 s for 300 findings, excluding ticket creation calls | daemon test timing |
| Hour units | every pin a multiple of 0,5h, none below 0,5h | unit test on the scale function |
| Reach | the audit routes answer only on the machine itself (same local-only listener as every other worklog route) | route test binds to 127.0.0.1 only |
| Double apply | 0 findings applied twice under a double-click or two tabs | concurrent-apply test |

## 6. Launch criteria

- [ ] Every MUST in §4.1 has a passing test
- [ ] The error path of each journey is exercised
- [ ] The NFR numbers in §5 are measured, not assumed
- [ ] External check: `bun run typecheck` and `cargo clippy -D warnings` — the shared shapes agree across Rust and TypeScript
- [ ] Test seam(s): daemon handler tests over an in-memory database — catches: store, apply, stale, chaining / misses: the real Jira call
- [ ] Owner runs a real audit of 20 Nov 2026 and applies it on the page

## 7. Assumptions

| # | Assumption | Confidence | Blast radius if wrong |
|---|------------|-----------|-----------------------|
| A1 | Name is "Audit" because "Review" is taken (`/review` auto-send, ReviewDrawer) | High | rename only |
| A2 | Billable is judged by the ticket's Tempo account name; Mirres is not reachable | Med | billable % off for odd accounts |
| A3 | "Big unassigned" ≥ 60 min, "pin far" > 1h apart, night 22:00–06:00, "over estimate" > 150% | Med | more or fewer flags |
| A4 | Scale shares the extra time by the ticked tickets' current hours, remainder to the largest | Med | different split; Owner can note it |
| A5 | Ticket creation from the page uses the same path as `worklog ticket create`, assigned to the Owner | High | ticket lands on wrong person |
| A6 | Scale reads the day's Tempo line hours at apply time, not audit time; the stale check covers blocks only | High | wrong total if lines moved |
| A7 | The ticks for a scale finding are sent with the apply and not stored | High | ticks lost on reload |
| A8 | No delete step: a block that should not be billed is marked personal instead | Med | Owner deletes by hand |
| A9 | "No tickets ticked" and "day already at 8h" leave the finding open with that message, so it can be retried | Med | finding stuck |

## 8. Open questions

None.

## Appendix B — The 21 checks

| id | Flags | Threshold / rule | Main source | Typical steps |
|----|-------|------------------|-------------|---------------|
| wrong_ticket | work on a ticket that is about something else | session/commit topic ≠ ticket summary | transcripts, git, Jira | assign, create ticket |
| text_mismatch | line text does not match the ticket or the work | text names work the evidence does not show | worklog text, Jira | describe |
| ignored_folder_leak | work from an ignored folder on the timesheet | any block whose events are mostly from an ignored folder | worklog events | personal, split |
| day_not_8h | a workday whose Tempo lines are not 8h | ≠ 8h on Mon–Fri | worklog lines | scale day |
| big_unassigned | a work block with no ticket | ≥ 60 min | worklog blocks | assign, split |
| mixed_block | one block holding several jobs | ≥ 2 projects/sessions each ≥ 15 min | events, transcripts | split, assign |
| weird_text | broken, vague or ticket-title-copy text | judgement; quote it | worklog text | describe |
| other_customer_text | text naming a different customer than the ticket's | any other customer name | worklog text, accounts | describe, assign |
| short_text | text too short for an invoice | one word or < 10 letters | worklog text | describe |
| internal_leak_text | internal words in customer text | "Claude", tool names, chat paste, emoji, secrets | worklog text | describe |
| not_icelandic | text not in Icelandic | judgement | worklog text | describe |
| done_ticket | hours on a ticket closed earlier | Done ≥ 1 day before the work | Jira | assign, create ticket |
| account_folder_mismatch | ticket's customer ≠ repo/folder customer | customer names differ | Jira account, folder | assign |
| over_estimate | ticket far over its estimate | > 150% of estimate | Jira | none (info) |
| odd_hours | weekend or night work | Sat/Sun, or 22:00–06:00 | worklog blocks | none (info), personal |
| double_counted | the same minutes on two tickets | overlap ≥ 15 min | worklog blocks | duration, split |
| pin_far_from_blocks | a pin far from the blocks' time | differs by > 1h | worklog lines | pin hours |
| jira_time_elsewhere | Jira already has time from outside worklog | Jira time > worklog's synced time | Jira | none (info) |
| absence_rule | absence plus work over 7,85h | absence + work > 7,85h | worklog, calendar | pin hours |
| billable_room | APRÓ-internal time while customer work happened | overlap ≥ 30 min with customer evidence | transcripts, git, Slack | assign, pin hours |
| personal_misclassified | personal block that looks like work, or the reverse | folder/ticket says the opposite | worklog | personal |

## Appendix C — Steps

| Step | Needs | Fails when |
|------|-------|-----------|
| assign | a block, a ticket key or "ticket from step N", or none to clear | block missing; step N not a ticket creation |
| split | a block, minutes for the first part | minutes ≥ block length |
| length | a block, minutes | minutes 0 |
| text | a block, the new text | text blank |
| personal | a block, personal yes/no | block missing |
| pin hours | a day, a ticket, hours (half-hour units) or none to clear | not a half-hour multiple |
| create ticket | summary, description, account | Jira refuses |
| scale day | a day, candidate tickets | none ticked; day already ≥ 8h |

A block is named by its id, or as "first part" / "second part" of the split in step N of the same finding.

## Appendix A — Glossary

| Term | Means |
|------|-------|
| Audit | One stored check of a period, with its findings |
| Finding | One problem on one day, with evidence and fix steps |
| Step | One exact edit worklog can make (assign, split, length, text, personal, pin, create ticket) |
| Stale | A finding whose block changed after the audit was stored |
| Billing period | 20th of one month to the 19th of the next, named after the month it ends in |

## Amendment 2026-11-25

What changed and why: the Owner reviewed the Audit page and needs more about each block to make a valid approve/skip choice, with what is wrong highlighted. Five MUSTs added; nothing removed. The last evaluator's open fixes (phone list layout, Escape on notes, "Open" weight) ride with the same task.

| ID | Priority | Requirement | Acceptance |
|----|----------|-------------|------------|
| FR-21 | MUST | Each finding MUST open with one plain sentence saying what is wrong, set apart from the rest of the card | page test renders the problem line first |
| FR-22 | MUST | Each finding MUST list every block it touches with its time and length, folder, current ticket with the ticket's title and status, current text, where its time came from (sources with counts), whether it is synced to Tempo, and whether it is personal | page test with a fetched block and ticket |
| FR-23 | MUST | For each block, the fields the fix changes MUST show old → new, the old value struck through and the new one highlighted; a split shows the two new lengths | page test: assign and split |
| FR-24 | MUST | A ticket that was Done before the block's day, and a ticket whose title does not share a word with the block's text or folder, MUST be marked on that block | page test for each mark |
| FR-25 | MUST | Each block row MUST link to that block in the day view | page test: link href |

## Amendment 2026-11-25 (b)

FR-18's parenthetical "(rework happens in chat as a new audit)" contradicted the Owner's grill-me decision: noted findings are reworked in chat like a normal edit session, the assistant asks before each change, and may store a new audit only if the Owner asks. FR-18's requirement itself (only open findings apply; applied/failed/stale never apply again) is unchanged.

## Amendment 2026-11-28

The Owner found the finding cards still hard to read: one change was told three times (fix steps, old → new rows, result sentences). Each finding now shows ONE Before / After table of the blocks it touches; it is the same table before applying (the decision) and after (the record). This is how FR-22 and FR-23 are met from now on: Before = the blocks as recorded by the audit, After = the blocks the fix produces (or produced); changed cells are highlighted and marked in text. Step sentences remain only in the confirm list. Evidence, folder, sources and Tempo state move behind one "Why" disclosure per finding. No FR is removed.

## Amendment 2026-11-30

The six text checks (`text_mismatch`, `weird_text`, `other_customer_text`, `short_text`, `internal_leak_text`, `not_icelandic`) target the per-ticket line text a sync sends, which worklog stores per ticket per day. A step could only change a block's own description, which does not reach that text once a line text exists. Added (Owner chose option 1):

| ID | Priority | Requirement | Acceptance |
|----|----------|-------------|------------|
| FR-26 | MUST | A finding MUST be able to set a ticket's line text for a day, recording the text it replaces | apply sets the text; test |
| FR-27 | MUST | A line-text step whose recorded old text differs from the current text MUST NOT apply and MUST mark the finding stale | test with a changed text |
| FR-28 | MUST | The Owner MUST see the line text as Before → After on the finding | page test |

## Amendment 2026-11-30 (b)

The Owner asked that small corrections to an audit replace the finding in place instead of a new audit.

| ID | Priority | Requirement | Acceptance |
|----|----------|-------------|------------|
| FR-29 | MUST | The Assistant MUST be able to replace an open finding's title, evidence, steps and expected blocks in place; its note stays | update then read shows the new content and the old note |
| FR-30 | MUST | Replacing a finding that is not open MUST be refused with the reason | test: applied finding refused |

## Amendment 2026-11-30 (c)

The Owner logs sick days and vacation (APRÓ absence tickets APRO-2, APRO-3, APRO-10, APRO-11, APRO-12) as the exact 7,85 h workday, or what fills a mixed day up to it. Line hour pins were half-hour only, in code and in the table's CHECK. Owner chose the migration.

| ID | Priority | Requirement | Acceptance |
|----|----------|-------------|------------|
| FR-31 | MUST | A day's hours for an absence ticket MUST accept any positive number of seconds; other tickets stay half-hour | test: APRO-10 28260 s stored, APRO-1 28260 s refused |
| FR-32 | MUST | Existing databases MUST keep every stored line text and pin across the change | migration test copies rows |
