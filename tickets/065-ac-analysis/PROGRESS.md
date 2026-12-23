# 065 - Progress

Updated: 2026-12-23 05:43 UTC

## State

Code, tests and docs are complete. Interface for 066 and 067: [contract.md](contract.md).

## Next step

Decide the two test changes below, then the full test run and the merge.

## Decisions and assumptions

- 2026-12-23: the operating point settles all switches to their control voltage, as `.dc` does; `.op` keeps the start state of netlist switches. Reason: an amplifier with a closed switch must not be seen as open; the two can differ, documented.
- 2026-12-23: no operating point gives the existing E1040. Reason: ENG-05 asks for the error of `.op`.
- 2026-12-23: infinite slope at the operating point gives E1161. Reason: never a silent 0 or NaN.
- 2026-12-23: exact gradient for more than 8 controls only in `.ac`, the transient keeps its finite differences. Reason: no transient bit may change.
- 2026-12-23: a pivot counts as singular against the largest term of its own sum, not against its column. Reason: legal nearly floating circuits have small columns.
- 2026-12-23: phase in the CSV is in (-180, 180], in `.meas ac` continuous. Reason: `when phase_deg(out)=-180` must work.
- 2026-12-23: 12 digits in the CSV. Reason: C5 needs 1e-9.
- 2026-12-23: the CSV also has currents and part signals. Reason: same choice as the transient CSV.
- 2026-12-23: `--format bin`, `--thin`, `--record checks` and `on-fail` are refused. Reason: no meaning or no format yet.
- 2026-12-23: noise sources silent, state machines and `time` constant. Reason: they are waveforms, not small signals.

## Ideas

- `.meas ac` with `avg`, `rms` and expressions; `.step` around `.ac`; import of `.ac` from LTspice schematics.

## Rejected approaches

- Singular test relative to the column: it refuses legal circuits with nearly floating nodes.
- Finite differences for the slopes: exact derivatives exist, differences are only the check in the tests.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-math -p lohuwika-core -p lohuwika-spice -p lohuwika-cli`, fast tests | 1968 passed; 2 failed (see Test changes) |
| `cargo test --release -p lohuwika-cli --test ac_analysis` | 28 passed; 0 failed |
| C10, 5000 nodes, 100 points, release without LTO, busy machine | median of 5 runs 2.04 s (2.03 to 2.32 s) |
| all netlists with `.tran` in the repository, build before and after, 17 digits, also `--fixed-step` | 270 runs: 178 with bit-identical data, 79 that end with the same error and no data, 13 not compared (over 60 s), 0 different |
| clippy, whole workspace; `cargo fmt --check` | clean |

## Test changes

Proposed, not made (the coordinator decides): `.ac` is supported now, two tests use it as the unsupported directive.

- `inline_netlists_report_their_errors` (`crates/lohuwika-cli/tests/cli.rs`)
- `unsupported_directive_is_rejected` (`crates/lohuwika-spice/tests/spice_import.rs`, was TC-064-1)

Proposal: another directive that stays unsupported, for example `.sens`; same message with the other name.

## Open problems

- `generic_inductor_coupled` in a netlist ignores its `coupling` without a message, in the transient too and
  before this ticket: the second winding stays at 0 V. Needs its own ticket. `.ac` with coupling is tested
  only through `Circuit::coupled_inductors`.
