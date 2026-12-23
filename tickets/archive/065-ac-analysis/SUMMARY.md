# 065 - Summary

- Result: `.ac dec|oct|lin` gives magnitude and phase (or real and imaginary part, `--ac-format ri`) of every net;
  `.meas ac` finds peaks and corner frequencies. Docs: [ac-analysis.md](../../../docs/api/ac-analysis.md).
  Interface for 066 and 067: [contract.md](contract.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/065-ac-analysis/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the operating point settles all switches to their control voltage, as `.dc` does; `.op` keeps the start state of netlist switches | an amplifier with a closed switch must not be seen as open; the two can differ, documented |
| 2026-12-23 | no operating point gives the existing E1040 | ENG-05 asks for the error of `.op` |
| 2026-12-23 | infinite slope at the operating point gives E1161 | never a silent 0 or NaN |
| 2026-12-23 | exact gradient for more than 8 controls only in `.ac`, the transient keeps its finite differences | no transient bit may change |
| 2026-12-23 | a pivot counts as singular against the largest term of its own sum, not against its column | legal nearly floating circuits have small columns |
| 2026-12-23 | phase in the CSV is in (-180, 180], in `.meas ac` continuous | `when phase_deg(out)=-180` must work |
| 2026-12-23 | 12 digits in the CSV | C5 needs 1e-9 |
| 2026-12-23 | the CSV also has currents and part signals | same choice as the transient CSV |
| 2026-12-23 | `--format bin`, `--thin`, `--record checks` and `on-fail` are refused | no meaning or no format yet |
| 2026-12-23 | noise sources silent, state machines and `time` constant | they are waveforms, not small signals |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-math -p lohuwika-core -p lohuwika-spice -p lohuwika-cli`, fast tests | 1968 passed; 2 failed (see Test changes) |
| `cargo test --release -p lohuwika-cli --test ac_analysis` | 28 passed; 0 failed |
| C10, 5000 nodes, 100 points, release without LTO, busy machine | median of 5 runs 2.04 s (2.03 to 2.32 s) |
| all netlists with `.tran` in the repository, build before and after, 17 digits, also `--fixed-step` | 270 runs: 178 with bit-identical data, 79 that end with the same error and no data, 13 not compared (over 60 s), 0 different |
| clippy, whole workspace; `cargo fmt --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 3034 passed 0 failed 17 ignored (batch of 065 279 110 287 289) |

## Test changes

`.ac` is supported now, two tests used it as the unsupported directive. They use `.sens` now, same message (TC-065-1, TC-065-2).

- `inline_netlists_report_their_errors` (`crates/lohuwika-cli/tests/cli.rs`)
- `unsupported_directive_is_rejected` (`crates/lohuwika-spice/tests/spice_import.rs`, was TC-064-1)

## Not verified, open points

- `generic_inductor_coupled` in a netlist ignores its `coupling` without a message, in the transient too and
  before this ticket: the second winding stays at 0 V. Needs its own ticket. `.ac` with coupling is tested
  only through `Circuit::coupled_inductors`.
- No comparison with ngspice (not available here); references are formulas and transients of this engine.
- 066 needs a solve with the transposed matrix, 067 an eigenvalue solver.
