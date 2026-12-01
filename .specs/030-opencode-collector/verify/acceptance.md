# Acceptance — 030 OpenCode collector (2026-12-01, HEAD 22d7188)

| Criterion | Command | Exit | Showed |
|---|---|---|---|
| FR-01 | `cargo test --manifest-path rust/Cargo.toml -p worklog-core collectors::opencode::tests::second_run_adds_no_events -- --exact` | 0 | 1 test executed |
| FR-02 | `cargo test --manifest-path rust/Cargo.toml -p worklog-core collectors::opencode::tests::typed_messages_become_prompts -- --exact` | 0 | 1 test executed |
| FR-03 | `cargo test --manifest-path rust/Cargo.toml -p worklog-core collectors::opencode::tests::helper_prompts_are_skipped -- --exact` | 0 | 1 test executed |
| FR-04 | `cargo test --manifest-path rust/Cargo.toml -p worklog-core collectors::opencode::tests::busy_minutes_roll_up_to_root -- --exact` | 0 | 1 test executed |
| FR-05 | `cargo test --manifest-path rust/Cargo.toml -p worklog-core collectors::opencode::tests::window_is_respected -- --exact` | 0 | 1 test executed |
| FR-06 | `cargo test --manifest-path rust/Cargo.toml -p worklog-core collectors::opencode::tests::prompt_text_is_scrubbed_and_capped -- --exact` | 0 | 1 test executed |
| FR-07 | `cargo test --manifest-path rust/Cargo.toml -p worklog-core collectors::opencode::tests::missing_db_is_empty -- --exact` | 0 | 1 test executed |
| FR-08 | `cargo test --manifest-path rust/Cargo.toml -p worklog-core collectors::opencode::tests::readonly_open_is_readonly_on_a_writable_file -- --exact` | 0 | 1 test executed |
| FR-08 (bytes) | `cargo test --manifest-path rust/Cargo.toml -p worklog-core collectors::opencode::tests::db_is_not_modified -- --exact` | 0 | 1 test executed — fixture bytes unchanged after a run |
| FR-09 | `cargo test --manifest-path rust/Cargo.toml -p worklog-cli cli::tests::collect_all_includes_opencode -- --exact` | 0 | 1 test executed |
| FR-10 | `cargo test --manifest-path rust/Cargo.toml -p worklog-core collectors::opencode::tests::bad_db_records_health -- --exact` | 0 | 1 test executed |
| §5 run time < 2 s | `time worklog collect opencode --days 2` (real db) | 0 | real 0.29 s, events=196 — see verify/CHK001.md |
| Real check (CHK001) | human | human | 30 prompts + 99 busy minutes stored; block criterion waived by Owner — verify/CHK001.md |
