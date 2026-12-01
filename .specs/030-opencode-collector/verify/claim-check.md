FR-01 — CONFIRMED — cargo test -p worklog-core ...second_run_adds_no_events -- --exact — exit 0, 1 passed; asserts count 2 then unchanged after 2nd run
FR-02 — CONFIRMED — ...typed_messages_become_prompts — exit 0, 1 passed; 2 typed -> 2 claude_turn, folder/session set, synthetic/system ignored
FR-03 — CONFIRMED — ...helper_prompts_are_skipped — exit 0, 1 passed; child and grandchild user rows -> 0 events
FR-04 — CONFIRMED — ...busy_minutes_roll_up_to_root — exit 0, 1 passed; 3 assistant rows (incl. helper/grandchild), 2 minutes -> 2 events on root folder (only got[0] folder asserted)
FR-05 — CONFIRMED — ...window_is_respected — exit 0, 1 passed; rows at since-1s and at until excluded (also at_since/until-1ms kept)
FR-06 — CONFIRMED — ...prompt_text_is_scrubbed_and_capped — exit 0, 1 passed; secret redacted, 2048 cap, UTF-8 boundary 2047
FR-07 — CONFIRMED — ...missing_db_is_empty — exit 0, 1 passed; Ok, events_written 0, ok-health key set
FR-08 — CONFIRMED (caveat) — ...readonly_open_is_readonly_on_a_writable_file — exit 0, 1 passed; asserts is_readonly on open_readonly(); the spec's "bytes unchanged" assertion is in db_is_not_modified, which the row does not name
FR-09 — CONFIRMED — -p worklog-cli cli::tests::collect_all_includes_opencode — exit 0, 1 passed; parse target, All list contains Opencode
FR-10 — CONFIRMED — ...bad_db_records_health — exit 0, 1 passed; garbage db -> Err, err health key set, ok key absent
§5 run time — CONFIRMED (per CHK001.md only, not re-run) — CHK001.md records `real 0.29` s, events=196, errors=0 (note: used --days 2, spec measures --since 2026-11-30)
CHK001 — CONFIRMED as recorded: events 30 prompts/99 busy minutes stored; CHK001.md states block criterion NOT MET, then Owner waived it 2026-12-01 (waiver text only, not independently verifiable)
