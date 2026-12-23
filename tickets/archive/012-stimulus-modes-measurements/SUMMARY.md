# 012 - Summary

- Result: parts can have driving quantities (`[[drives]]`, format 0.2). `.stim <instance> <drive> <mode>` gives
  their value: `constant`, `steps`, `ramp`, `pwl`, `sine`, `profile`, `random`. Three synthetic profiles are
  shipped. Measurement files with units work for `pwl` and `[[tests.expect]]`. Docs:
  [library.md](../../../docs/api/library.md#driving-quantities), [SPEC](../../../library/SPEC.md#63-driving-quantities-drives).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/012-stimulus-modes-measurements/PROGRESS.md` on the ticket branch, the
  commit before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | format stays 0.2: `[[drives]]`, `stim`, `unit` in `[[tests.expect]]` | 0.2 is in no release yet and the change only adds keys; a 0.1 file with them gets E0003 |
| 2026-12-23 | own codes E0270 (arguments), E0271 (no such instance), E0272 (two `.stim` lines), E0273 (header of a measurement) | the ticket names no text for these; inside of the reserved range |
| 2026-12-23 | E0260 to E0273 are explained in `docs/api/library.md`, not in `lohuwika-libcheck explain` | as E0200 to E0234; the guard `every_code_has_negative_test` fixes the list of the validator |
| 2026-12-23 | a drive is a hidden voltage source with the net `s(<inst>.<drive>)` | works in every solver path without new engine code; the column exists as for signals |
| 2026-12-23 | new `Interference::CutSine` for `sine` with limits | exact values and time steps at the bends |
| 2026-12-23 | `<n>` of W0260 is the number of result rows with the stimulus outside | the ticket does not define it; the count does not depend on `--record` or `--ratings` |
| 2026-12-23 | before the first time of `steps` the drive has its `default` | the ticket leaves it open |
| 2026-12-23 | `random` is a first-order low-pass with 40 points per period of the bandwidth | bandwidth and deviation are clear; a longer run only continues the series |
| 2026-12-23 | a profile name in two libraries is an error | else the order of `--library` would decide silently |
| 2026-12-23 | a probe other than a single `V()` or `I()` needs the key `unit` | the unit of an expression is not known |
| 2026-12-23 | binary files of `run --format bin` keep the order of the solver columns; without all of them they have no key | `--reuse` put signals into wrong columns (found here, older than this ticket) |
| 2026-12-23 | result files name a `.stim` file without its folder, with a hash of the path | people share these files (270); joined with 270 at the merge, own test |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli -p lohuwika-spice -p lohuwika-libformat -p lohuwika-libcheck` without speed tests | 1726 passed; 0 failed; 6 ignored |
| of these: `cli --test stimulus` / `--test stimulus_profiles`, `libformat --test measurement` | 42 passed / 1 passed, 9 passed; 0 failed |
| `cargo test --release -p lohuwika-core` without speed tests | 494 passed; 0 failed; 2 ignored |
| `lohuwika-libcheck check --deny-warnings library/` | 44 files: 0 errors, 0 warnings |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| full local run after the merge of `dev` | 2750 passed 0 failed 17 ignored (batch of 252 012 278) |

## Test changes

None.

## Not verified, open points

- `lohuwika-libcheck merge` does not copy `profiles/`; a missing profile is then E0264. Written in the SPEC.
- `lohuwika library-test` does not print W0260.
- `--reuse` of a part with hidden columns (for example `generic_opamp`) is refused with E1461. Before it was E1012 or wrong columns. `--cache` works for them.
- No shipped part has a drive yet (tickets 014 to 017).
- Binary files with signals that a development version wrote before this ticket still have the wrong order with `--reuse`; no release wrote such files.
- Windows: only by CI.
