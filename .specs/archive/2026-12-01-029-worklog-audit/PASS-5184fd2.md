# PASS 5184fd2 — worklog audit (029)

| Gate | Command | Exit | Executed |
|---|---|---|---|
| rust format | `cargo fmt --manifest-path rust/Cargo.toml --all -- --check` | 0 | n/a |
| rust lint | `cargo clippy --manifest-path rust/Cargo.toml --all-targets --all-features -- -D warnings` | 0 | n/a |
| rust tests | `cargo test --manifest-path rust/Cargo.toml` | 101 | 2668 |
| web typecheck | `cd web && bun run typecheck` | 0 | n/a |
| web audit tests | `cd web && bun test components/AuditRun.test.tsx components/AuditBlocks.test.tsx app/actions-audit.test.ts` | 0 | 143 |
| web build | `cd web && bun run build` | 0 | n/a |
| branch review | `flow:review-diff` 1ae3a14..369ea1a (34 agents, blind re-score ≥ 80) | 0 | n/a |

rust tests exit 101 is one test that fails at Base: `daemon_tasks::tasks_lists_the_cached_assigned_ticket_for_a_monday` (verify/baseline-tests.txt); 2667 of 2668 pass.
Branch review: 1 kept finding (scale_pins beside an exact absence pin) fixed in 2e2b924 with two tests; 2 low-impact tidy-ups fixed in 5184fd2; 14 dismissed below 80.

Not checked: full web `bun test` — hangs after components/BlockContextMenu.test.tsx with 4 BlockContextMenu failures, identical at Base (verify/baseline-tests.txt); the audit web files above run green on their own. `flow check` cannot locate the project (Cargo.toml and package.json live in rust/ and web/), so the gates were run directly from CLAUDE.md's commands.
