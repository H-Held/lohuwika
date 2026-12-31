# 381 - Summary

- Result: `lohuwika session` runs past the end of `.tran`, answers no notification, uses no snapshot id twice, and survives a wrong `stop`.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `93aede47`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | random values still end with `.tran`; `load` names these sources | they are made before the run; without an end they would need endless memory |
| 2026-12-31 | `Transient::time` stays at the last target after a failed step; an earlier target than the last accepted step is E0350 | LoHuWiKa#029 C14 wants the first, its test is unchanged |
| 2026-12-31 | a `stop` in a file of requests still ends the `advance` before it | the client may send `stop` at any time; the docs say it now |

## Tests

- `t381_*` in `cli/tests/session.rs` and `core/tests/stepwise.rs`, and one unit test in `session_cmd.rs`.
- Seen with the old program: R1 to R5. The two engine tests fail with the old engine.
- R9: 128 of 299 targets near 1000 s were passed by up to one step (step doubling, both methods).
- Not tested alone: notices of a failed `advance` (R8); R10 and R11 are docs.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `93aede47` (Linux, local; one batch with 379, 102, 380) | 4538 passed, 4 failed (browser), 30 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52895827356 at `93aede47` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

## Test changes

None.
