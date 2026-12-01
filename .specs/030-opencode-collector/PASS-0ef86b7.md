# PASS — 030 OpenCode collector @ 0ef86b7

| Gate | Command | Exit | Executed |
|---|---|---|---|
| test | `cargo test --manifest-path rust/Cargo.toml` | 101 | 2683 (2682 passed, 1 failed — red at Base, see below) |
| lint | `cargo clippy --manifest-path rust/Cargo.toml --all-targets --all-features -- -D warnings` | 0 | n/a |
| format | `cargo fmt --manifest-path rust/Cargo.toml --all -- --check` | 0 | n/a |
| slop scan | `slop-check --base 808f9d0 --no-tools` | 0 | n/a |
| branch review | `flow:review-diff 808f9d0..22d7188` (7 lenses) + security re-run + inline 3-voter panel | 0 | n/a |
| acceptance | `verify/acceptance.md` (11 cargo rows, each 1 test executed) | 0 | 11 |

The one failing test, `daemon::tests::daemon_tasks::tasks_lists_the_cached_assigned_ticket_for_a_monday`, fails at Base 808f9d0 too (`verify/baseline-tests.txt`) and lives in a file this feature does not touch (NOTES.md `Discovered:`).

Not checked: `flow check` test gate: it times out at its 120 s limit on this suite, so the suite was run directly (row above); review-diff security lens: its prompt files are missing, covered by an inline 3-voter panel (NOTES.md `Ruling:`).
