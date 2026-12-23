# 017 - Progress

Updated: 2026-12-23 09:55 UTC

## State

All parts, tests and docs are written. TC-017-1 was refused; C7 is solved without a change of a test. Nothing is
committed.

## Next step

The full local run and the merge.

## Decisions and assumptions

- 2026-12-23: expressions of a part read an `enum` as the place of its word, from 0 (`lohuwika-spice`, `library/SPEC.md`
  section 7). R2 wants the enum `emf_shape`, and an expression could not read one before. Small format extension.
- 2026-12-23: `mode` of the DC and three-phase part is a comparison in a signal. A state machine would force the general
  solver and change the default results. It feeds nothing, so it cannot make the solver chatter.
- 2026-12-23: `generic_motor_bldc_3ph` has more than R2 asks: `load_torque` (common rule of all motors), `r_core`
  (1 kOhm parallel to each inductance; without it the rectifier rings undamped and the run hangs), and signals for the
  back-EMF shape and the extra loss. `inertia` ends at 100 kg*m^2: above it no operating point is found.
- 2026-12-23: the hub part controls the motor current; `v_motor = v_emf + r_motor * i_ref`.
- 2026-12-23: electrical braking is limited to `0.4 * v_emf / r_motor` (96 % of the highest power). At the exact maximum
  the slope of the root has no limit and Newton does not converge at a full battery.
- 2026-12-23: the charging current falls over `v_regen_taper` (2 V) below `v_bus_regen_max`. With 0.5 V the loop with a
  soft supply oscillates.
- 2026-12-23: a throttle too small for the speed brakes with the same limits, and not at all with `-regeneration`.
- 2026-12-23: the hub part has a bus capacitor with series resistance (`c_bus`, `r_bus_esr`). Without the capacitor a
  soft supply has no solution at the off threshold. Without the resistance its conductance at 1e-11 s puts rounding noise
  into the currents. `i_bus` does not contain its current.
- 2026-12-23: levers below 0.1 % count as released, as events of the state machine.
- 2026-12-23: `eta_conv` ends at 0.5. At 0.1 a small battery cannot deliver the power and its voltage collapses.
- 2026-12-23: `pole_pairs` of the hub part only changes `f_electrical`.
- 2026-12-23: `generic_generator_hub_bldc` of the catalogue is no own part.
- 2026-12-23: C12 gives the existing enum error E0210.

- 2026-12-23: in `generic_motor_dc` the element `Btorque` stands before `Bemf`. No equation changed. See "Cause of C7".

## Cause of C7

`mot014_c15_default_features_change_nothing` compares every digit with version 0.1.0 and failed with the new drives and
signals. Measured with an instrumented copy of the solver below `target/`; the solver itself is unchanged.

- The compiled solver (`compiled/mod.rs`, `compiled/lu.rs`) fixes one pivot order before the run. It makes two orders and
  takes the one with fewer operations.
- To test a pivot it needs a value for each derivative of a formula. That is a random number, and its seed is the **slot
  number** of the derivative. Each added drive or signal moves the slots of all formulas by one.
- In the column of `omega` stand the pivot `omega/omega` (1e-5 in the first sample) and `k_e` of `Bemf`. The pivot
  counts as good while the random number of `k_e` is at most 1e-3. Then `omega` is eliminated before the winding current,
  else after it. Another order adds in another order, and the last digits move.

| Added to the part of `dev` | Slot of `k_e` | Random number | Digits |
|---|---|---|---|
| nothing | 31 | 2.5e-6 | same |
| one drive or signal alone, whichever | 32 | 2.2e-4 | differ: `omega` early costs 982 operations, late 979 |
| `shaft_torque` with its term in `Btorque` | 32 | 2.2e-4 | same: 994 against 1014 |
| and `shaft_speed` | 33 | 0.79 | differ |
| and `torque_shaft` | 34 | 7.2e-3 | differ |
| and `p_shaft` | 35 | 8.2e-9 | same |
| and `mode` (all five) | 36 | 1.6e-3 | differ |
| all five, `Btorque` before `Bemf` | 39 | 1.7e-9 | same: 1154 against 1174 |

- So no single unknown is the cause, and neither is a size limit, the scaling or the error estimate of the step.
- The place of the drives and signals in the file has no effect: 1296 combinations of place and form, none had the same
  digits. Their columns are eliminated before the motor.
- Before the change the largest differences were, relative to the peak of the column: `v(x1.n1)` 8.9e-11, `v(x1.n2)`
  9.1e-11, `v(x1.omega)` 2.7e-10, currents 1.0e-10, time 5.0e-13.
- **Limit:** the equality holds for the tested circuits. New digits against the part of `dev`: none for the two runs of
  C15, the default motor at 12 V, a series resistor, a sine supply, load steps, and a run with three features. A chopper
  with a switch and a diode (5 ms) takes 19 502 rows instead of 19 606; its speed differs by at most 5.8e-8 of the peak,
  1.1e-9 at the end. 014 found the same kind of difference.
- The next formula in this part can move the digits again. Then look at the order of the elements first.

## Ideas

- Solver: seed the test value of a derivative with its row and column instead of its slot. Then an added column would not
  change the pivot order of the rest. This needs an own ticket, because it moves the last digits of other circuits.

- The engine could scale large capacitors at very short steps. The battery part has 14 400 F.
- Diodes of the bridge for a descent with `v_emf` above the bus voltage.

## Rejected approaches

- Mass as a capacitor of 100 F, energies on 1 F: rounding at short steps. Now 1 uF with scaled currents.
- Motor inductance as an element `L`: fails at 1 H at steps of 5 ps. Now a scaled capacitor.
- `regen_active` and `regen_limited` as inputs with exact crossing: 14 000 steps when the value rests at the limit.
- Smaller capacitors in the battery part: did not help, the part is unchanged.
- Four unused signals in `generic_motor_dc` so that `mot014_c15` passes again: no use of their own.
- The shaft torque as an element of its own: every current source `B` adds 1e-12 S at its node. That is a real change of
  the friction by 1e-7, and all rows differ.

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

## Test changes

None. TC-017-1 (compare `mot014_c15` within 1e-8) was proposed and refused, see "Cause of C7".

## Open problems

- `.stim shaft_speed` with a jump and `+speed_input` needs a very large torque for one step.
- Behind a supply that takes no current back and cannot carry the motor, the controller restarts every `t_restart`.
  Such a run is slow (some seconds for 20 s).
- The three-phase part needs about 1 s for 8 ms with a rectifier.
