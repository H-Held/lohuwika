# 015 - Relay and push button with contact bounce - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Reference values computed by
`crates/lohuwika-cli/tests/data/controls/reference.py` into `reference.json`.

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika-libcheck check --deny-warnings library/
./target/release/lohuwika library-test library/
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | libcheck command above | exit 0; the part ids of the ticket present with `generic_` prefix |
| C2 | R1 | negative | Temp library copy with part id `servo_vendor_x` | libcheck fails on the existing id rule, exit 1 |
| C3 | R2 | positive | Generated test: every adjustable parameter at `min` and at `max`, 1 ms tran | no engine error, outputs finite |
| C6 | R3 | negative | Probe `s(X1.nothing)` | existing probe error, exit 1 |
| C15 | R9,R10 | positive | Relay: ramp coil voltage 0 to `2*v_pull_in` at 1 V/s, then back | pull-in when `coil_current` first >= `v_pull_in / r_coil` (state change time error <= 1 ns); `contact_closed` goes 1 exactly `t_operate` later (+- 1 ns); drop-out at `<= v_drop_out / r_coil`, contact opens `t_release` later |
| C16 | R10 | negative | Coil voltage between `v_drop_out` and `v_pull_in` from released start | relay stays released (hysteresis), `contact_closed` = 0 all run |
| C17 | R10 | positive | `coil_current` step response | `L/R` time constant within 2 % |
| C18 | R9 | negative | `v_drop_out` >= `v_pull_in` | error with exact text recorded in `PROGRESS.md` and tested (`E0202` or the library-test negative text) |
| C19 | R11 | positive | `+bounce`, `bounce_count` 3, `seed` 5, twice | contact has 1 + 6 transitions within `bounce_time` after the switch, ends closed; both runs byte-identical |
| C20 | R11 | negative | Same, `seed` 6 | transition times differ from seed 5 in at least 1 transition |
| C21 | R12 | positive | Relay, contact carries 1 A, `r_on` 20 mOhm | `v_contact` = 20 mV within 1 %; `p_contact` = 20 mW within 1 % |
| C22 | R12 | negative | Contact carries 2 x `i_contact_max` | `contact_overload` = 1; below the limit it is 0 for the whole run |
| C33 | R17 | positive | Button, `.stim X1 pressed steps 0:0 1m:1 5m:0` | `contact_closed` 1 from 1 ms to 5 ms (edges within 1 ns); `v_contact` = I * 20 mOhm within 1 % |
| C34 | R17 | negative | `pressed` ramp up to 0.5 only | stays open (threshold 0.6), `n_transitions` = 0 |
| C35 | R17 | positive | `normally_closed=true` | closed while `pressed` = 0, open while pressed |
| C36 | R17 | negative | `+bounce` with `bounce_count` 0 | `error[E0202]` (min 1) |
| C43 | R3 | positive | Each part, 1 s run in a normal circuit | every signal named in the requirements of the part exists as column and is finite; power signs: into the part positive |

## Required tests

- `ctl015_c01` ... `ctl015_c47` in `crates/lohuwika-cli/tests/controls.rs`
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances not loosened; wrong reference values lead to a decision.
