# 229 - Progress

Updated: 2026-12-23 03:55 UTC

## State

Code, tests and docs are complete. Not committed. All checks of `eval.md` pass. Four existing tests in
`crates/lohuwika-cli/tests/library_parts.rs` still expect the old `SKIP` lines and E0208, see "Test changes".

## Next step

Decide on TC-229-2, then the full test run and the merge.

## Decisions and assumptions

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

## Ideas

- Locate `when` conditions like input thresholds, on request in the part file.
- Slots in the compiled solver, when a large circuit with a machine is too slow.

## Rejected approaches

- State as a node voltage with a tiny capacitor: Newton sees the jump, the time is not exact.
- Interpolation of the crossing only: not exact on curved voltages. It only gives the first guess now.
- New `ControlKind` for the memory: breaks an existing test.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release` of core, spice, libformat, libcheck, cosim, cli without `speed_*` | 2113 passed; 4 failed (the four of TC-229-2) |
| `cargo test --release -p lohuwika-core --test state_machine` | 10 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test state_machines` (C5 to C9, C16, C17, C20, C21) | 18 passed; 0 failed |
| `lohuwika library-test library`: 4 parts with a state machine | 10 tests pass, no expected value changed |
| `lohuwika-libcheck check --deny-warnings library/` | 43 files: 0 errors, 0 warnings |
| fmt, clippy (whole workspace), `cargo deny check` | clean |
| Speed without a machine, median of 15, CPU time before and after | RC ladder with 100 stages 1.11 s and 1.03 s, 20 diodes 0.82 s and 0.84 s; the machine was busy, the difference is noise |
| CSV before and after: ladder, diodes, buck (adaptive and fixed step), led-pwm, emc-immunity | same bytes |

## Test changes

- TC-229-1 (approved): `library_reference_tests` wants no `SKIP` line. Row in [TEST_CHANGES.md](../../docs/TEST_CHANGES.md).
- TC-229-2 (needed, not made): `lib010_c20`, `lib010_c21`, `lib010_c22` and `lib010_c23` in the same file expect that the
  four loads are skipped or refused. The ticket removes exactly that.

## Open problems

- TC-229-2.

- 2026-12-23: TC-229-1 and TC-229-2 done, see docs/TEST_CHANGES.md.
