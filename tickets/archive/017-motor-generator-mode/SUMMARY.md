# 017 - Summary

- Result: motors as generators. `generic_motor_dc` 0.3.0 has a driven shaft (`shaft_torque`, `shaft_speed` with
  `speed_input`, `mode`). New parts `generic_motor_bldc_3ph` (phase voltages) and `generic_motor_hub_bldc` (scooter with
  controller, regenerative braking, `cruise`). Docs: [generator-motors.md](../../../docs/parts/generator-motors.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/017-motor-generator-mode/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | expressions of a part read an `enum` as the place of its word, from 0 (`lohuwika-spice`, SPEC section 7) | `emf_shape` of R2 needs it |
| 2026-12-23 | `generic_motor_bldc_3ph` has `r_core` parallel to each inductance | a rectifier else rings without damping and the run hangs |
| 2026-12-23 | electrical braking at most `0.4 * v_emf / r_motor` | 96 % of the highest power; at the exact maximum Newton does not converge |
| 2026-12-23 | charging limit falls over `v_regen_taper` (2 V) below `v_bus_regen_max` | no oscillation with a soft supply |
| 2026-12-23 | hub part has `c_bus` with `r_bus_esr`, outside of `i_bus` | a soft supply else has no solution; rounding at short steps |
| 2026-12-23 | levers below 0.1 % count as released | jumps of the current are events, not comparisons |
| 2026-12-23 | throttle that is too small for the speed brakes with the same limits | one rule for all braking currents |
| 2026-12-23 | `mode` is a comparison in a signal | a state machine changes the solver of the default motor |
| 2026-12-23 | in `generic_motor_dc` the element `Btorque` stands before `Bemf` | same digits as version 0.1.0 in the tested circuits (C7) |
| 2026-12-23 | `generic_generator_hub_bldc` is no own part | the hub part with `regeneration` covers it |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test generator` (C1 to C6, C8 to C34, limits of all three parts) | 35 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test motors` (C7) | 22 passed; 0 failed |
| `--test library_parts --test loads --test stimulus --test state_machines --test sources --test part_limits` | 39, 22, 42, 19, 29, 23 passed; 0 failed |
| `--test test_pairs --test docs_commands --test site --test package --test differential` | 3, 7, 9, 8, 2 passed; 0 failed; 2 ignored (need the C++ program) |
| `cargo test --release -p lohuwika-spice -p lohuwika-libformat -p lohuwika-libcheck`, without medium and slow | all passed |
| `lohuwika library-test library` | 122 passed, 0 failed |
| `lohuwika-libcheck check --deny-warnings library` | 59 files, 0 errors, 0 warnings |
| C23: 600 s of `urban_scooter_drive`, 15 623 rows | 2.85 s wall time, median of 5, on a machine with other builds (load 13 on 8 cores); RMS 0.21 km/h; `e_regen_wh` 1.49; closure 1.3e-5 |
| `cargo fmt --all --check`, clippy for the whole workspace | clean |
| full local run after the merge of `dev` | 3348 passed 0 failed 17 ignored (batch of 239 066 301 302 017) |

## Test changes

None. TC-017-1 was proposed and refused.

## Not verified, open points

- **C7, digits of the default DC motor:** the solver tests its pivots with random numbers whose seed is the slot of a
  formula. New drives and signals move the slots, the pivot order changes, and the last digits move. With `Btorque` before
  `Bemf` the digits are the same in the tested circuits. Other circuits can differ by rounding: a chopper with a
  diode by at most 5.8e-8 of the peak of `speed`, 1.1e-9 at the end of 5 ms. Without the new order it was at most 2.7e-10
  in the circuit of `mot014_c15`. The next new formula in this part can move the digits again.
- All default values are assumed. No measurement of a real motor or scooter was compared.
- Windows and Rust 1.80 were not run here.
- A supply that cannot carry the hub motor makes it restart every 0.1 s; such a run takes some seconds.
- The three-phase part with a rectifier takes about 1 s for 8 ms.
