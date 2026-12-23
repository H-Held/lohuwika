# 300 - Progress

Updated: 2026-12-23 09:45 UTC

## State

Code, tests and docs are done, all checks of `eval.md` pass. Not committed.

| Check | Result |
|---|---|
| C1 | passed: E1316, exit 1, no JSON file |
| C2 | passed: the same |
| C3 | passed: the whole report is in a new test, which also passes with the old code |

## Next step

Coordinator: review, full test run, merge.

## Decisions and assumptions

- 2026-12-23: refuse instead of running `.ac` and `.dc`: R1 allows both; a new analysis in `robust` is a feature (version Y), this is a fix.
- 2026-12-23: the check is "no `.tran`", not "has `.ac` or `.dc`": later analyses, for example `.noise` (066) and `.loop` (239), are refused too.
- 2026-12-23: E1316 comes before E1310: else a user adds a `.check` first and then gets the next error; `.op` alone gave E1310 before.
- 2026-12-23: the help text names `.tran` at exit code 1: it lists the reasons.

## Rejected approaches

- Run `.ac` and `.dc` per variant: a feature, can be its own ticket.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --lib --test robust --test cli --test usage_errors --test test_pairs --test docs_commands --test outputs`, fast tests | 163 passed; 0 failed |
| `--test robust t300` with the old `robust_cmd.rs` | 2 passed; 1 failed: `t300_c1_c2_other_analyses_are_e1316`, the old program gives exit 0 and `baseline pass` |
| `robust` with all 9 `examples/*/circuit.cir`, default faults and all three kinds, program without the fix (build of 298) against the new one | same text and exit code. 5 netlists give a report, also the same JSON; 4 stop with the same error |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |

## Test changes

None, only new tests.

## Open problems

- `robust` still cannot test the faults of an `.ac` or `.dc` netlist.
- Not run here: the full run, `speed_medium`, `speed_slow`, `cargo deny check`, Windows.
