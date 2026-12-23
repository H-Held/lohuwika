# 218 - Progress

Updated: 2026-12-23 12:50 UTC

## State

Code, tests and docs are complete. Two existing tests need a change, see "Test changes". They fail until then.

## Next step

Decide on TC-218-1 and TC-218-2, change the two tests, run the full test suite, merge.

## Decisions and assumptions

All 2026-12-23.

- `--temp` wins over `.temp`, with a notice when the values differ. Reason: a command line is the later choice. Only
  `run` has the option; `robust`, `test` and `fit` take `.temp`.
- Wrong `--temp`: E0510 with exit code 2, like every wrong command line. `.temp`: exit code 1 as in the ticket.
- Exactly -273.15 is E0510 too: `T` = 0 K divides by zero.
- `.dc temp` builds the circuit again per point and wins over both, with a notice.
- MOSFET: `kp` and `vto` as in ngspice level 1, sources in `docs/api/temperature.md`. `phi` default 0.6 V.
- A part with a drive in degC (LED, lamp, motor, batteries, solar panel) keeps its elements at 27 degC. Reason: it
  models its temperature itself. Without this rule `.temp 85` raised the LED voltage by 0.15 V. The drive does not
  follow `.temp`: notice.
- BJT, switches and parts without a temperature: notice, unless 27 degC.
- `temper` in netlist expressions follows the temperature. It was always 27 before.
- The die temperature of power monitors is the circuit temperature.
- `--mc` and `--wc` also change resistors with `tc1=`. Without this they would be left out silently.
- The result cache has the temperature in its key. Old entries are misses once.
- E0510 and E0511 are only in the docs, not in `lohuwika-libcheck explain`: that table has library codes only, and a test
  fixes its length (78). The neighbours E1041 and E1160 are the same.
- `generic_resistor.toml` said 25 degC, the engine uses 27. The text is corrected.

## Rejected approaches

- New field in `FlattenOptions`: breaks an existing test and every program that writes all fields. Now `flatten_at`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-spice --test temperature` | 11 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test temperature` | 15 passed; 0 failed |
| `cargo test --release -p lohuwika-spice -p lohuwika-core -p lohuwika-libcheck -p lohuwika-libformat`, fast | 1221 passed; 0 failed; golden included |
| `cargo test --release -p lohuwika-cli`, fast | 1628 passed; 2 failed: only the tests of TC-218-1 and TC-218-2. In an earlier run `room::tests::c5_budget_for_two_results_holds_two` failed once under load; three repeats and the last run passed |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| old and new program, `run` of all netlists of the repository, with and without library | 400 runs equal, 0 differ, 6 runs (3 netlists) above the time limit of 20 s not compared |

## Test changes

Needed, not made. Both tests check the old refusal or warning.

- TC-218-1: `temperature_of_the_thermal_noise` (`lohuwika-cli`, `tests/noise_analysis.rs`).
- TC-218-2: `temperature_changes_nothing_yet_and_says_so` (`lohuwika-cli`, `tests/dc_sweep.rs`).
- The new code of both is in the summary of the ticket and passes in temporary copies of the files.

## Open problems

- No comparison with ngspice: not available here.
- `.op` has 1e-12 S from every node to ground besides GMIN. The tests of C1, C4 and C6 subtract this term too. The
  ticket names only GMIN.
- The import of LTspice files (`import asc`) does not take over `.temp`.
