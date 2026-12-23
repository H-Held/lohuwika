# 229 - Summary

- Result: state machines of parts run in the engine and in `library-test`. Threshold crossings and timeouts are
  exact to 10 ps, whatever the largest step. Columns `s(<instance>.state)`, `s(<instance>.<variable>)`, error E0234.
  Docs: [library.md](../../../docs/api/library.md#state-machines).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/229-state-machines-in-engine/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the machine is core code (`sim/circuit/machine.rs`); what it keeps lies in slots of the solver state, a slot is a control like the time | snapshots restore it, no Newton iteration sees a jump, branch values are normal sources |
| 2026-12-23 | crossings: repeat the step until the one that crosses is at most 5 ps long | exact for every curve and method; no polynomial model needed |
| 2026-12-23 | one transition per machine, then solve again at the same time (at most 0.1 ps later), then check again | a transition sees the circuit of the new state; 1001 in a row give E0234 |
| 2026-12-23 | `"*"` is every state except the target | `library/tests/valid/state_machine_full.toml` else loops without end |
| 2026-12-23 | levels at the start come from the operating point and are no edges; `.op` and `.dc` stay in `initial` after `on_enter` | `generic_temp_sensor_1wire` starts with a high bus |
| 2026-12-23 | `when` and `guard` are checked at accepted steps only | SPEC section 11 says so; documented |
| 2026-12-23 | a state without a value: value of the branch, else 0 A or 0 W; a missing resistance is E0209 | SPEC does not say it; 0 Ohm would be wrong |
| 2026-12-23 | expressions name the memory as a voltage with a reserved name, no new `ControlKind` | a new variant breaks the exhaustive match in the existing `spice_expr.rs` |
| 2026-12-23 | circuits with a machine use the general solver (fallback `state machine`) | the compiled solver has no slots |
| 2026-12-23 | E0234 is shown as `error[E0234]` by `run`; in `test`, `robust` and `--power` it is part of `simulation failed: E0234: ...` | the ticket asks for `run` only |
| 2026-12-23 | E0208 is not used any more, its rows are gone; `Outcome::Skip` stays in the public API | nothing is refused or skipped now |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core --test state_machine` | 10 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test state_machines` (C5 to C9, C16, C17, C20, C21) | 18 passed; 0 failed |
| the four shipped parts with a state machine in `library-test` | 10 tests pass, no expected value changed |
| `lohuwika-libcheck check --deny-warnings library/` | 0 errors, 0 warnings |
| clippy, whole workspace; `cargo deny check` | clean |
| speed without a machine, median of 15 (before, after) | RC ladder 1.11 s, 1.03 s; diodes 0.82 s, 0.84 s: noise; same CSV bytes |
| full local run after the merge of `dev` | 2577 passed 0 failed 17 ignored (batch of 099 019 229 266 275) |

## Test changes

TC-229-1, TC-229-2 (tests of the skipped parts in `library_parts.rs`; stricter than before): [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).

## Not verified, open points

- An input pulse shorter than one time step can be missed; documented.
- `when` and `guard` are only as exact as the largest step; documented.
- Not tested together with `--cosim` and `--power`.
