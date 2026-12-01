2026-09-25 · 005-multi-tenant-infra-folders · PR #47 merged (dec8200) · split multi-tenant infra folder time between customers
2026-09-26 · 006-billing-deildir-super-blocks · PR #50 merged (d9bcb65) · deildir per customer, super blocks per (customer, deild), splits on every block, batched change notices
2026-09-30 · 009-firefox-addon-popup-refresh · PR #70 merged (3b31904) · Firefox popup status sign + record outside work hours
2026-09-30 · 010-compress-blocks-after-90-days · PR #72 merged (c2446bb) · blocks kept forever; 90-day-old raw events compressed into per-block cards
2026-10-01 · 011-tempo-ticket-auto-pick · PR #74 merged (00d6e27) · ticket origin (event/auto/manual) with a manual lock, stored ticket-line text + union hours + hours override synced to Tempo
2026-10-02 · 012-tempo-hub · PR #76 merged (17857e1) · My Tasks (Jira status, comments, AI draft), Tempo read-back guard against double-sending, week close-out with gap flag and one-click Sync week
2026-10-04 · 013-jira-assistant · PR #93 merged (7dee46f) · worklog ticket get/start/find/move/create/hints + account suggest/relearn with a learned clue log, GENAI-only writes, ADF ticket text, merged-PR Done hints at session start and on My Tasks
2026-10-05 · 015-claude-code-mods · PR #96 merged (b65dd5c) · Claude Code terminal mod: footer hours on the prompt hint, daily unsynced/short reminder, branch ticket toast + context + Ticket: trailer, /wl review pane; hook-run branch ticket fallback; hook install embeds and registers the mod
2026-10-05 · 016-ask-for-the-session-ticket-at-start · PR #107 merged (15b1a80) · mod asks the session's Jira ticket once at start (branch, recent, create, skip), records it, hands create/find to Claude, re-asks after /clear; hint stops asking
2026-10-06 · 017-verdict-does-more · PR #113 merged (870c5fd) · Verdict supervised by the daemon (switch, state, restarts), shortlist filing with past-fix examples and order check, one-tap picks, clear ticket picks, Tempo text checks with needs-a-look, decision log + nightly scorecard + eval --replay, 17:00 auto-send and today's Review section
2026-10-06 · 018-daily-helpers · PR #116 merged (35020d6) + fix PR #118 (d7bb316) · Tempo errors name the cause, one half-hour rounding shown as Tempo bills it, undo of the last 20 block changes, ask + where-did-I-stop, monthly customer report, standup draft posted to the Daily thread, footer nudges, pre-send checklist + fresh read-back, already-in-Tempo check before send, 17:00 recap with gap actions; /nudges never reads Keychain on the request path
2026-10-08 · 019-ticket-blocks-ai-text-tempo · PR #130 merged (8828dc0) · + on the day page logs a ticket block from a rough note; the AI writes the description in the background (rough note kept, origin note/ai/hand), Regenerate with a confirm before replacing a hand edit, Writing… while the job runs, "still writing — check back" at 30 s, synced blocks go dirty, block estimate never overwrites a note block
2026-10-09 · 002-billing-export · draft spec only, never built; archived as not pursued · Billing Export (per-day invoicing-form line items)
2026-10-09 · 003-browser-slack-event-routing · verified, PASS 4709a48; archived after the fact · Browser + Slack events routed to the right block
2026-10-09 · 004-verdict-routing · verified, PASS fb3a1a9; archived after the fact · Verdict routing
2026-10-09 · 006-block-clues-and-detail-panel · verified, PASS 904434c; archived after the fact · Block clues, attribution and detail view
2026-10-09 · 007-session-lanes-and-fresh-descriptions · verified, PASS f7cbfe3; archived after the fact · Session lanes and fresh descriptions
2026-10-09 · 008-session-customer-pins · verified, PASS b11c0be; archived after the fact · Session customer pins
2026-10-09 · 014-no-tempo-daily-log-overview · verified, PASS b2934dc; archived after the fact · Logged — see what's really in Tempo, and one home for Jira/Tempo
2026-10-09 · loose-docs · DATA-SOURCES, TIMELINE-REPORT, USER-STORIES, ZERO-TOUCH + timeline screenshot moved to archive · background docs, no spec
2026-10-09 · 019-google-calendar-3lo-login · verified, PASS c79ffcb; merged #135 · Google Calendar login (worklog collect gcal --auth)
2026-10-11 · 021-time-leaks · verified, PASS fb7801b; merged #158, follow-up #161 · Time leaks — honest totals, loud failures, ignore reasons, loose ends, tidy-up
- 2026-10-15 · 025-pin-ticket-hours · merged ffbbd7a
- 2026-10-15 · 020-tempo-estimate-per-person · merged eaaa049
- 2026-10-15 · 022-topic-stats-and-search-fixes · merged eaaa049
- 2026-10-15 · 023-topic-atlas · merged eaaa049
- 2026-10-15 · 024-topic-starfield · merged eaaa049 · archived with CHK001 (live-copy + Chrome check) still open, by owner request
- 2026-10-16 · 026-block-right-click-menu · merged 8dbf4bf
- 2026-10-20 · 028-customer-safe-tempo-descriptions · merged fa22089
- 2026-12-01 · 029-worklog-audit · merged 788d99f
