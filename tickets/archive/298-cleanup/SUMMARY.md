# 298 - Summary

- Result: review of 286, 030, 234, 015, 235 and of 282, 280, 236, 014, 016, 065. 5 bugs found (not fixed, one of them known
  as 299), 2 small cleanups, no behaviour change. Report with the commands for every bug:
  [2026-12-23-298-cleanup.md](../../../docs/reviews/2026-12-23-298-cleanup.md).
- Merged into: dev
- Version impact: none
- Last complete progress: `tickets/298-cleanup/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Findings

| # | Ticket | File | Kind | Finding | Result |
|---|---|---|---|---|---|
| B1 | 065, 064 | cli `src/robust_cmd.rs` (`simulate`) | bug, wrong result | `lohuwika robust` runs a transient for a netlist with `.ac` or `.dc` and evaluates `.meas ac` and `.meas dc` on it | 300 |
| B2 | 065, 014, 016, 237, 233 | core `src/sim/circuit/ac.rs` (`Linear::device`: time 0), `library/parts/` with `time > 0 ? ... : ...` | bug, wrong result | `.ac` takes the branch of the start: angle of the motor, state of charge of the batteries and rotor of the wind turbine stand still, no message | 301 |
| B3 | 030 | core `src/sim/circuit/transient/shooting.rs` (`run_rows`) | bug, wrong result | `--shoot`: the first row has old values in every column that is no state: net voltages and part signals too, not only currents. `.check` and `--ratings strict` fail because of it | known: 299, which names only the currents |
| B4 | 065 | spice `src/import/sources.rs`, `src/import/ac.rs` (`drive`) | bug, small | `V1 a 0 ac 1 ac 2` gives 3 V, the sum; with `dc 1 dc 2` the last value counts | 302 |
| B5 | 065, 072 | spice `src/asc/directive.rs` | bug, small | `import asc` drops `.ac` with "not supported by lohuwika", but `lohuwika run` has it now | 303 |
| R1 | 015, 233, 234 | cli `tests/relay_button.rs`, `servo.rs`, `led_lamp_pot.rs`, `support/part_file.rs` | duplication | test body of the id without `generic_` three times, `last` twice | fixed: helpers in `part_file.rs` |
| R2 | 065, 287 | `docs/api/ac-analysis.md` | documentation | said that netlists have no coupled windings; 287 added them | fixed |
| K1 | 015, 235, 236 and others | cli `tests/` | duplication | `want` and `all` are similar in several test files | kept: two or three lines each, with other data or conditions |
| K2 | 260 | spice `src/parts/expand.rs` | duplication | E9 of 278, K2 of 289 | skipped: file of a running ticket |
| K3 | 229 | core `src/sim/circuit/transient.rs` | duplication | E11 of 278, K3 of 289 | skipped: 223 and 281 have `crates/lohuwika-core/src/sim/` |
| K4 | 016 | five battery files | duplication | nearly the same model five times | kept: the part format has no shared model, and the test `rechargeable_parts_have_the_same_model` guards it |
| K5 | 030, 014 | core `shooting.rs`, `generic_motor_dc.toml` | other | `--shoot` with `generic_motor_dc` always ends with E0363: the angle of the shaft never repeats | kept: loud, needs a new feature |
| K6 | 015 | `docs/api/dc-sweep.md`, `docs/parts/relay-button.md` | other | in a `.dc` sweep the relay stays released at 12 V; both pages do not say that state machines stand still there | kept: a decision of the owner of the page, see below |
| K7 | 063, 016 | cli `src/step_cmd.rs` | other | `--mc` without any toleranced element says `yield 4/4` without a message; the tolerances of the battery parts have no effect | kept: the limit is documented in `tolerance.md`, a warning would change the output |
| - | 286, 234, 235, 236, 282, 280 | - | - | no further finding | - |

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the body of the three tests of the id without `generic_` is one helper; the tests stay | same text, code and exit code are checked: no test change |
| 2026-12-23 | K2 and K3 of 289 stay open | their files belong to running tickets |
| 2026-12-23 | B3 gets no second ticket | 299 has it; the report names more affected columns |
| 2026-12-23 | no entry in `CHANGELOG.md` | users see no difference, as in 278 and 289 |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test servo --test led_lamp_pot --test relay_button --test lab_supply --test solar_panel --test wind`, fast tests | 21, 25, 21, 14, 13, 14 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test docs_commands --test test_pairs --test robust --test shooting --test ac_analysis --test outputs`, fast tests | 7, 3, 24, 27, 28, 17 passed; 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| full local run | 3264 passed 0 failed 17 ignored (batch of 281 298 013 173 304) |

## Test changes

None.

## Not verified, open points

- B1, B2, B4, B5 need tickets. B3 is 299, but it is larger than 299 says.
- B2: battery and motor were compared with transients, the wind turbine not, the servo was not run with `.ac`.
- 282 was only read. The test files of 014, 016, 030 and 065 were not reviewed.
- Skipped files (running tickets): list in the report.
- No benchmark: no change for speed.
