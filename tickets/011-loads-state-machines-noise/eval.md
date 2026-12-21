# 011 - Loads, state machines and noise sources in the engine - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Test parts for edge cases live in
`crates/lohuwika-cli/tests/data/loads/` (test-only parts, `generic_*` ids).

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika library-test library/
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | Fixed-current load 20 mA on 5 V source, op | source current = 20 mA within 1e-6 relative |
| C2 | R1 | negative | Branch with `mode = "curve"` and key `expr` (belongs to another mode) | validator error E0004, exit 1 |
| C3 | R2 | positive | Power load P = 1 W, v_min 0.5 V, V ramped 2..12 V (PWL, `.tran` 10 ms) | I = 1/V within 1e-6 relative at every stored point |
| C4 | R2 | negative | Same load at V = 0.1 V | I = V / (0.5^2/1) = 0.4 A within 1e-6 relative; not 10 A (limit v_min checked) |
| C5 | R3 | positive | Test part with input `din` (high 2.5 V, low 1.5 V) and states idle/busy, `rising(din)` goes to busy with value 10 mA, `after = 1 ms` back to idle (2 mA) | current is 10 mA between edge and edge + 1 ms, 2 mA otherwise |
| C6 | R3 | negative | Test part where `after` refers to unknown state | validator error E0100, exit 1 |
| C7 | R4 | positive | Ramp 0 to 5 V in 1 ms at `din`, max step 1 ms | state change time = time where the ramp crosses `high`, abs error <= 1 ns |
| C8 | R4 | positive | Timeout 1 ms after the edge of C7, max step 1 ms | state change at edge time + 1 ms, abs error <= 1 ns |
| C9 | R4 | negative | Ramp that stops at 2.0 V (between low and high) | no state change (hysteresis), state column stays 0 for the whole run |
| C10 | R5 | positive | Test burst part with `seed = 7` in `[model.noise]`, `.tran` 1 s, run twice | both CSV outputs byte-identical, at least one burst |
| C11 | R5 | negative | Copy of that test part with `seed = 8` | CSV differs from seed 7 in at least 1 sample |
| C12 | R5 | negative | Test burst part without `seed` in `[model.noise]` | `error[E0232]: noise source '...': seed required` |
| C13 | R6 | positive | `generic_fan_4pin` with duty 50 % | current = linear interpolation of its CSV at 50 % within 1e-6 relative |
| C14 | R6 | negative | Curve file with x column 0, 2, 1 | `error[E0092]`, text names the column and `2 is followed by 1` |
| C15 | R6 | negative | Curve file missing | `error[E0090]`, text names the file |
| C16 | R3 | negative | State machine with state never reached | `error[E0101]`, text names the state and the initial state |
| C17 | R3 | negative | Test part with two states that switch each other at the same time point | `error[E0234]` after 1000 transitions, run stops, no hang (test timeout 10 s) |
| C18 | R7 | positive | `lohuwika library-test library/` | all parts `PASS`, no `SKIP` line |
| C19 | R7 | negative | Copy `library/`, change an expected value of `generic_fan_4pin` by +10 %, run on the copy | `error[E0206]` (from LoHuWiKa#010), exit 1 |
| C20 | R8 | positive | C5 run | column `s(X1.state)` is 0, then 1, then 0 at the times of C5 |
| C21 | R8 | negative | Test part whose state `values` names a branch that does not exist | validator error E0103, exit 1, no CSV |
| C22 | R5 | positive | Test parts of type `white` and `pink`, each with a fixed `seed`, run twice | each pair byte-identical, output not constant |
| C23 | R5 | negative | Same parts with another `seed` | each CSV differs in at least 1 sample |

## Required tests

- `library_reference_tests`, `library_reference_tests_detects_wrong_value` (from 010)
- Tests `lib011_c01` ... `lib011_c23` in `crates/lohuwika-cli/tests/loads.rs`
- Golden test and CLI golden test unchanged and passing.

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Every new E-code has an `explain` text and a negative test.
