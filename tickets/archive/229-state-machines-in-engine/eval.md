# 229 - State machines in the engine - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Test parts for edge cases live in
`crates/lohuwika-cli/tests/data/loads/` (test-only parts, `generic_*` ids).

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika library-test library/
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C5 | R3 | positive | Test part with input `din` (high 2.5 V, low 1.5 V) and states idle/busy, `rising(din)` goes to busy with value 10 mA, `after = 1 ms` back to idle (2 mA) | current is 10 mA between edge and edge + 1 ms, 2 mA otherwise |
| C6 | R3 | negative | Test part where `after` refers to unknown state | validator error E0100, exit 1 |
| C7 | R4 | positive | Ramp 0 to 5 V in 1 ms at `din`, max step 1 ms | state change time = time where the ramp crosses `high`, abs error <= 1 ns |
| C8 | R4 | positive | Timeout 1 ms after the edge of C7, max step 1 ms | state change at edge time + 1 ms, abs error <= 1 ns |
| C9 | R4 | negative | Ramp that stops at 2.0 V (between low and high) | no state change (hysteresis), state column stays 0 for the whole run |
| C16 | R3 | negative | State machine with state never reached | `error[E0101]`, text names the state and the initial state |
| C17 | R3 | negative | Test part with two states that switch each other at the same time point | `error[E0234]` after 1000 transitions, run stops, no hang (test timeout 10 s) |
| C20 | R8 | positive | C5 run | column `s(X1.state)` is 0, then 1, then 0 at the times of C5 |
| C21 | R8 | negative | Test part whose state `values` names a branch that does not exist | validator error E0103, exit 1, no CSV |

## Required tests

- Tests `lib229_c05` ... `lib229_c21` in `crates/lohuwika-cli/tests/state_machines.rs`
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`
- Golden test and CLI golden test unchanged and passing.

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Every new E-code has an `explain` text and a negative test.
