# Library parts in the simulator

Use parts of a part library ([library/SPEC.md](../../library/SPEC.md)) in a
netlist, and run the reference tests of a library. Ticket: LoHuWiKa#010.

```spice
* Capacitor with 50 mOhm series resistance behind 1 kOhm
V1 in 0 pulse(0 5 0 1u 1u 1 2)
R1 in out 1k
X1 out 0 generic_capacitor capacitance=10u esr=50m +esr
.tran 100u 50m
.end
```

```text
lohuwika run --library library rc.cir -o rc.csv
```

## `run --library <dir>`

`<dir>` holds a `library.toml`. The option may repeat: later libraries build on
earlier ones (SPEC section 3). Library files are only read. A library with any
error stops the run. Only `run` has the option (not `robust`, `test`, `report`).

```text
X<name> <node>... <part_id> [<param>=<value>]... [+<feature>|-<feature>]...
```

- Nodes in the order of the `[[pins]]` of the part.
- Values: SPICE numbers (`10u`, `1k`) or `{...}` expressions of `.param`.
  `enum` values are words, `boolean` values `true`, `false`, `1`, `0`.
- A `primitive` part also takes the name of the element parameter: `r=1k` for
  `resistance=1k` of `generic_resistor`.
- Features: defaults of the part, then `+f` and `-f` in order, then everything
  that `requires` asks for.
- A parameter of a feature that is off gives a warning and has no effect.
- The two `L` elements of a part with `coupling` are coupled
  ([SPEC.md](../../library/SPEC.md#134-inductor-data-inductor), LoHuWiKa#287). When the feature of one of them is
  off, a warning says that `coupling` has no effect.
- The inductance follows `l_vs_current` of the part, and a ferrite bead has the impedance of its tables in `.ac`,
  `.loop` and `.noise`.
  [Which analysis uses which table](../parts/inductors.md); a table without effect gives a warning (LoHuWiKa#316).
- A name that is also a `.subckt` of the netlist is the subcircuit.

Names are lower case, as all netlist names:

| Column | Content |
|---|---|
| `v(x1.n1)` | internal node `n1` of `X1` |
| `i(x1.l1)` | current of element `L1` (voltage sources, inductors, B sources) |
| `i(x1.<pin>)` | current into a pin, only when asked for ([pin currents](measurements.md#pin-currents)); an element of that name wins |
| `v(x1.u1.n1)` | part `U1` inside of `X1` |
| `s(x1.<signal>)` | signal of the part, after all other columns |
| `s(x1.state)` | state of the [state machine](#state-machines): 0 is the first `[[model.state_machine.states]]`, 1 the second |
| `s(x1.<variable>)` | variable of the state machine |
| `s(x1.<branch>)` | current of a [load branch](#loads-and-curves) in A |

## `library-test <dir> [--part <id>]`

Runs every `[[tests]]` entry of the library (SPEC section 14): `op`, `dc`, `tran`.
One line per test on standard output, then a summary.

| Line | Meaning |
|---|---|
| `PASS <part> <test>` | all expectations hold |
| `<file>:<line>:<col>: error[E0206]: ...` | expectation not met; the line points to it |
| `<file>:<line>:<col>: error[...]: ...` | part broken, the other parts still run |
| `NONE <part> has no reference test` | nothing to run |

Exit code: 0 no failure, 1 a failure or a library that cannot be loaded, 2
invalid command line. Warnings of a part are not printed. A pin without a connection gets 1 TOhm to ground.

## Noise sources

Parts with `kind = "noise_source"` ([SPEC section 12](../../library/SPEC.md#12-noise-and-interference-sources),
LoHuWiKa#230). The series of `white`, `pink` and `burst` is made before the run from `seed` and the parameters:

- Same seed, same bits on every system. A longer `.tran` only continues the series.
- Two instances of one part give the same series. For independent noise use parts with different seeds.
- `--mc` and `.step` do not change the series.
- The solver stops at every point: 4 per period of `bandwidth`, 8 per period of `f_max`. At most 1000000 points
  up to the stop time, else E0211.
- `burst`: `rise_time` must be shorter than the mean burst and the mean gap, else E0211:
  `rise_time must be shorter than duration` or `rise_time must be shorter than 1 / rate - duration`
  (LoHuWiKa#274).
- An operating point uses the value at time 0.

## Operational amplifier

`generic_opamp` is linear up to the supply limits. After an overdrive the output is linear again within
microseconds: its pole stops at the output limits (`min` and `max` of a signal,
[SPEC](../../library/SPEC.md#94-signals-modelsignals), LoHuWiKa#150). Two features, off by default, add limits of real
parts (LoHuWiKa#217). They need `r_out` above 0 (else E0211).

| Feature | Parameter | Effect |
|---|---|---|
| `slew_limit` | `slew_rate` (V/s, 0.5e6) | The output changes at most this fast |
| `current_limit` | `i_out_max` (A, 40 mA) | The output sources and sinks at most this current; a short circuit is `(vpos - v_headroom) / r_out` without it |

```spice
X1 inp inn out vcc 0 generic_opamp +slew_limit +current_limit slew_rate=0.3meg i_out_max=20m
```

Not modelled: input offset, bias currents, common-mode range, noise. The output current does not
flow through the supply pins.

## Charges and `ddt()`

A part element `type = "charge"` with `q` is a charge in C between its two nodes, for example a
voltage-dependent capacitance (LoHuWiKa#216, [SPEC 9.3](../../library/SPEC.md#93-elements-modelelements)).
Its current is `dq/dt`; the engine integrates the charge, so a nonlinear `q` moves exactly
`q(end) - q(start)`. `ddt(x)` in `expr` of a `B` element or an output is the time derivative of
`x`, integrated in the same way.

```toml
[[model.elements]]
name = "Qgd"
type = "charge"
nodes = ["d", "g"]
q = "cgd0 * v0 * atan(V(d, g) / v0)"

[[model.elements]]
name = "Bc"
type = "B"
source = "current"
nodes = ["p", "n"]
expr = "c * ddt(V(p, n))"
```

- A circuit with a charge element runs in the general transient solver, not the compiled one.
- `ddt(x)` adds a helper net `#(<item> ddt<n>)` at `dx/dt` V with 1 Ohm to ground.
- The small-signal analyses take `dq/dv` of every control as a capacitance.
- Outside of a part, `ddt()` is `E0500 ddt() is only allowed in part expressions`, exit 1. A
  charge element without `q` is E0501.

## Loads and curves

Parts of kind `load` run, for example `generic_led_strip` and `generic_load_custom` (LoHuWiKa#011). Rules: [SPEC](../../library/SPEC.md), sections 10 and 13.

- Every branch has a result column `s(<instance>.<branch>)`: its current in A, positive from the first
  node into the load. For `quantity` `resistance` and `power` it is the resulting current too.
- `quantity = "power"`: `I = P / V` above `v_min`, a resistor `v_min^2 / P` below. A supply that cannot
  give `P / v_min` stays below `v_min` when it starts from 0 V. Then raise `v_min` in the part.
- A curve is a function in every expression of the part. A curve over `time` sets time steps at its
  points.
- `extrapolation = "error"`: a value outside of the data ends the run with E1470 and exit code 3, as a
  violated limit of the part. `--ratings off` switches this check off; the end point counts then.

## State machines

Parts with `[model.state_machine]` ([SPEC section 11](../../library/SPEC.md#11-state-machines), LoHuWiKa#229), for
example `generic_fan_4pin` and `generic_temp_sensor_1wire`. The machine runs next to the analog solution.

**Time of a change**

- A crossing of `high` or `low` and the end of `after` are time steps of the solver. The state changes
  within 10 ps of them, whatever the largest step (above 1000 s: 1e-14 of the time). The tolerance of the
  solver still decides how exact the voltage at the input is.
- An input that passes a threshold and comes back inside of one time step is not seen. Set the largest
  step of `.tran` below the shortest pulse. Breakpoints of `PULSE` and `PWL` sources are always steps.
  The points that [the bus pins of a power monitor](power-monitor.md#pulses-inside-of-a-step) ask for do
  not exist here: they would change the steps of every circuit with such a part and a `SIN` source, and
  an input names no shortest pulse.
- `when` and `guard` are checked at every accepted step. Their time is only as exact as the largest step.
  For an exact time use an input.
- The row at the time of the change has the values before it, the next row those after it.

**Order at one time point**

1. Inputs take their new level. From 0 to 1 at `high` or above, from 1 to 0 at `low` or below.
2. Of the transitions that can fire, the one with the highest `priority` does, then the first in the list.
   At most one per machine. An edge counts only now: if no transition takes it, it is lost.
3. `on_exit` of the old state, `actions` of the transition, `on_enter` of the new state. Every action sees
   the variables of the action before it. `time_in_state` belongs to the old state until `on_enter`.
4. The circuit is solved again with the new values, then step 1 follows. After more than 1000 transitions at one time
   the run stops with E0234.

- `from = "*"` is every state except `to` itself.
- A transition from a state to itself runs all actions and starts `after` again.
- An `after` whose time has passed with a false `when` is checked again at every step.

**Start**

- The operating point, `.op` and every point of `.dc` belong to the state `initial`, after its `on_enter`.
- An input that is not below `high` there starts with 1. That is no edge.
- With `uic` the inputs come from the first solution after time 0.

**Values**

- A branch with `mode = "state_machine"` takes the value of the state, else its own `value`, else 0 A or
  0 W. A resistance without a value in a state gives E0209.
- `[[limits]]` can use the state too, for example `in_state(busy) ? time_in_state : 0`.
- `--steady` compares all columns: a variable that counts up never settles.
- Runs with a state machine use the general solver, not the compiled one.

## Batteries

Packs of `cells_series` times `cells_parallel` equal cells (LoHuWiKa#016). All values are synthetic.

| Part | Cell | Limits: charge, discharge, voltage |
|---|---|---|
| `generic_battery_li_nmc` | lithium-ion NMC, 2 Ah | 1 C, 3 C, 3.0 to 4.2 V |
| `generic_battery_li_lfp` | lithium iron phosphate, 2 Ah | 1 C, 3 C, 2.5 to 3.65 V |
| `generic_battery_lead_acid` | lead acid, 10 Ah, 6 in series | 0.3 C, 3 C, 1.75 to 2.4 V |
| `generic_battery_nimh` | nickel metal hydride, 2 Ah | 1 C, 5 C, 1.0 to 1.5 V |
| `generic_battery_primary_alkaline` | alkaline, 2.5 Ah, not rechargeable | none, 1 C, 0.8 to 1.7 V |

```spice
X1 bat 0 generic_battery_li_nmc cells_series=10 cells_parallel=2 soc_init=0.8 +protection
R1 bat 0 20
.tran 1 1800
```

| Column `s(<instance>.<name>)` | Content |
|---|---|
| `soc`, `q_remaining_ah`, `e_remaining_wh` | State of charge 0 to 1, charge in Ah and energy in Wh of the pack |
| `ocv`, `v_term`, `v_rc1`, `v_rc2` | Open-circuit voltage, terminals, RC pairs, for the pack in V |
| `i_batt`, `p_batt` | Current in A and power in W, positive while discharging |
| `i_charge_allowed` | Highest charging current now: 0 for a full or open pack |
| `charge_violation`, `discharge_violation`, `overvoltage`, `undervoltage` | 1 while a limit is passed |
| `protect_open` | 1 while `+protection` keeps the pack open |
| `i_soc` | Current in A that changes the charge: after efficiency, Peukert's law and self-discharge |

- **Limits** only set their signal. With `+protection` a violation opens the pack for `t_protect`, and as long
  as a voltage of the cells is outside. Then it closes and tries again.
- **Empty:** the voltage under load goes to 0 V, softly over the last `soc_knee` of the charge. A current source that
  still pulls gives a small negative voltage at the resistances.
- **Full:** a charging current source meets twice the open-circuit voltage; a charger with a voltage limit only gives
  a leakage. An alkaline cell blocks a charging current with 1 GOhm.
- `+temperature` scales `r0` with the drive `cell_temp`. The curve and the capacity do not depend on temperature.
- `peukert_k` above 1 refers to the current C/20. Below it the cell gives more than `capacity_ah`.
- Capacities are in Ah and energies in Wh; the unit list of the part format has neither, so the parts declare them with
  the unit `1`.
- The run starts at `soc_init` with settled RC pairs. For a load step from rest use a source that starts at 0 A.

## Driving quantities

A part with `[[drives]]` ([SPEC section 6.3](../../library/SPEC.md#63-driving-quantities-drives),
LoHuWiKa#012) takes values that are no voltages, for example irradiance or speed.

```spice
X1 a 0 my_part
.stim X1 x steps 0:1 1m:3 2m:2
.stim X1 y pwl file=meas/run1.csv col=sun
```

- Modes: `constant`, `steps`, `ramp`, `pwl`, `sine`, `profile`, `random`. Without `.stim` the drive has its
  `default`. The result column is `s(<instance>.<drive>)`.
- Instances in subcircuits have the name of the result columns: `.stim xk.x1 x constant 1`. A `.stim` line
  inside of `.subckt` is an error.
- Values can be `{expressions}` of parameters, also with `.step`, `--mc` and `.dc`. `.op` and `.dc` take the
  value at 0 s.
- File paths are relative to the file with the `.stim` line. `--cache` and `--reuse` know the content of the
  files.
- Before 0 s nothing counts: a `pwl` file or `steps` with negative times starts with its value at 0 s.
- `random` is a first-order low-pass with the given bandwidth. `sigma` is the standard deviation. A longer
  run only continues the series.
- Outside of `min` and `max` the value is clamped. The run ends with
  `warning: W0260 drive '<drive>' of '<instance>' clamped to [<min>, <max>] <n> times`, `<n>` is the number of
  result rows with the stimulus outside. The exit code stays. `lohuwika library-test` does not print it.

## Motors

**Rules of all motor parts** (LoHuWiKa#014)

- The shaft load is the parameter `t_load` plus the drive `load_torque`. Positive resists forward rotation.
  The load is active, as a hanging weight: at standstill it turns the motor backwards.
- Every speed, current, torque and power is a column `s(<instance>.<name>)`. Power into the terminals is positive.
- In steady state `p_el = p_loss_cu + p_loss_fric + p_loss_extra + p_mech`. While speed or current change,
  the rest is the energy stored in the inertia and the inductance.
- Induction motors `generic_motor_ac_3ph` and `generic_motor_ac_1ph`: [induction-motors.md](../parts/induction-motors.md).

**`generic_motor_dc`**

```spice
V1 a 0 12
X1 a 0 generic_motor_dc r_winding=1.2 k_e=0.03 k_t=0.03 inertia=1e-4 +brush_drop
.stim X1 load_torque steps 0:0 0.5:0.02
.tran 1m 2 uic
```

| Column | Unit | Content |
|---|---|---|
| `speed`, `rpm`, `angle` | rad/s, rpm, rad | Shaft; `angle` starts with 0 at time 0 |
| `i_arm`, `v_emf` | A, V | Armature current, back-EMF |
| `torque_el`, `torque_load` | N*m | `k_t * i_arm`; `t_load + load_torque` |
| `p_el`, `p_mech` | W | Into the terminals; `torque_load * speed` |
| `p_loss_cu`, `p_loss_fric` | W | Winding; viscous and Coulomb friction |
| `p_loss_extra` | W | Brush drop, and `(k_e - k_t) * speed * i_arm` |
| `efficiency` | % | `p_mech / p_el`, 0 below 1 nW. Of use only in steady motor operation |
| `temp_winding` | degC | Winding; the ambient without `+thermal` |

| Feature | Parameters | Effect |
|---|---|---|
| `brush_drop` | `v_brush` (0.5 V) | Voltage drop against the current; below `v_brush` no current flows |
| `coulomb_friction` | `t_coulomb` (0.001 N*m) | Friction torque `t_coulomb * tanh(speed / 0.5 rad/s)` |
| `thermal` | `tc_cu`, `r_th`, `c_th`, drive `ambient_temp` | Copper loss heats the winding, its resistance rises |

- Steady speed `(V - R T / k_t) / (k_e + R b / k_t)`, time constant `J R / (k_t k_e + R b)`, stall current `V / R`.
- `k_t = k_e` in SI units for an ideal motor. A larger `k_t` would make energy; the part does not refuse it.
- Without `uic` the run starts in the operating point: a supply that is on at 0 s gives a motor at full speed
  and, with `+thermal`, a warm winding.
- With a very large `inertia` (from about 1000 kg*m^2 for the default motor) the engine finds no operating point and
  starts from 0 V with a warning.
- As a generator: drives `shaft_torque` and, with `+speed_input`, `shaft_speed`; columns `torque_shaft`, `p_shaft`, `mode`.
  See [Motors as generators](../parts/generator-motors.md), also for `generic_motor_bldc_3ph` (phase voltages) and
  `generic_motor_hub_bldc` (scooter with regenerative braking) (LoHuWiKa#017).

**`generic_motor_stepper`** (LoHuWiKa#232)

```spice
* Two full steps of 20 ms with 1 A: +A, +B, -A
V1 a 0 pwl(0 0 0.1m 2 20m 2 20.1m 0 40m 0 40.1m -2)
V2 b 0 pwl(0 0 20m 0 20.1m 2 40m 2 40.1m 0)
X1 a 0 b 0 generic_motor_stepper +detent
.stim X1 load_torque constant 0.05
.tran 0.1m 0.2 uic
```

| Column | Unit | Content |
|---|---|---|
| `angle`, `angle_deg`, `steps` | rad, deg, 1 | Shaft; `steps` counts full steps, 0 is the equilibrium of +A |
| `speed`, `rpm` | rad/s, rpm | Shaft |
| `i_a`, `i_b` | A | Phase currents, positive into `a1`, `b1` |
| `torque_el`, `torque_load` | N*m | Of both phases, without the detent torque; `t_load + load_torque` |
| `torque_detent` | N*m | Only with `+detent`, else 0 |
| `p_el`, `p_mech` | W | Into both phases; `torque_load * speed` |
| `p_loss_cu`, `p_loss_fric` | W | Both windings; viscous friction |

- `+detent`: torque `-t_detent * sin(steps_per_rev * angle)`, `t_detent` 0.01 N*m. It holds the rotor at every full
  step, also without current.
- Static torque of one phase `k_m * I * sin(N * error)`, `N = steps_per_rev / 4`, `error` = angle to the equilibrium.
- **Lost steps:** compare `steps` with the number of steps of the driver. An overloaded rotor falls back by whole
  groups of 4 steps and stays wrong. Between two groups the difference is only the load angle, below 2 steps.
- The power balance has no `p_loss_extra`. It holds at standstill, at constant speed with sinusoidal currents, and
  else for the mean over whole steps: the torque of full steps pulsates, so energy moves in and out of the inertia.
- Ideal current sources do not damp the rotor. With little `friction` it then rings at every step and loses steps
  near its natural frequency `sqrt(N * k_m * I / inertia)`, without any load. Voltage sources damp it.
- Start with `uic`. An operating point with a load that nothing holds is a motor at its final speed, with an angle
  without meaning.

## Errors

Form: `<file>:<line>:<col>: error[<code>]: <text>`. Codes of the format check
(`E0001` to `E0120`) keep their meaning: `lohuwika-libcheck explain <code>`.

| Code | Meaning | Wrong | Correct |
|---|---|---|---|
| E0050 | Instance sets a parameter with `adjustable = false` | `X1 a 0 my_part r=2k` | `X1 a 0 my_part` |
| E0200 | No part with this id in the given libraries | `X1 a 0 generic_resistr` | `X1 a 0 generic_resistor` |
| E0201 | The part has no such parameter | `X1 a 0 generic_resistor foo=1` | `X1 a 0 generic_resistor resistance=1` |
| E0202 | Value outside of `min` and `max` of the parameter | `X1 a 0 generic_resistor r=0` | `X1 a 0 generic_resistor r=1m` |
| E0203 | The part has no such feature | `X1 a 0 generic_capacitor +leak` | `X1 a 0 generic_capacitor +esr` |
| E0204 | Number of nodes is not the number of pins | `X1 a generic_resistor` | `X1 a 0 generic_resistor` |
| E0205 | Model uses an element type, node or probe that does not exist | `type = "Q9"` | `type = "Q"` |
| E0206 | Reference test: result outside of the tolerance, or no result. Also from `lohuwika-libcheck check` for a sweep without points or with more than 100000 | - | Fix the model, or the value if its source says so |
| E0207 | No `library.toml` in the folder, or the library has errors | `--library library/parts` | `--library library` |
| E0209 | Valid model that the engine does not simulate, for example an element value that depends on `V()` | `r = "{1 + V(a, b)}"` | B source with the same law |
| E0210 | Parameter value is no number or no allowed word, or given twice | `r=1k r=2k` | `r=1k` |
| E0211 | Engine rejects the value of an element, for example a negative resistance | `r = "{0 - 5}"` | `r = "{5}"` |
| E0232 | Noise source of type `white`, `pink` or `burst` without `seed`: the run could not be repeated | `type = "white"` alone | `type = "white"` and `seed = 1` |
| E0234 | A state machine made more than 1000 transitions at one time: its states switch each other, no state is stable | `when = "1"` from `a` to `b` and from `b` to `a` | `after = "1 us"` in one of them |
| E0260 | Measurement file: the first column does not increase strictly | `0,1` then `0,2` | `0,1` then `1,2` |
| E0261 | Measurement file: unit is not in the [list](../../library/SPEC.md#19-measurement-files) | `x[furlong]` | `x[m/s]` |
| E0262 | Measurement file: a row has more or fewer fields than the header | `time[s],x[V]` and `0,1,2` | `0,1` |
| E0263 | Measurement file: a field is no finite number | `1,nan` | `1,0.5` |
| E0264 | Measurement file or profile not found or not readable | `pwl file=no.csv` | path relative to the netlist |
| E0265 | Unit of the file does not fit the drive | `W/m2` drive with `profile gusty_wind` | `profile day_irradiance` |
| E0266 | `random` without seed: the run could not be repeated | `random 5 0.5 100` | `random 5 0.5 100 seed=1` |
| E0267 | The part has no such drive | `.stim X1 speed constant 1` | a name of `[[drives]]` |
| E0268 | Unknown stimulus mode | `.stim X1 x wobble` | `.stim X1 x sine 5 1 50` |
| E0269 | Times of `steps` or `ramp` do not increase | `ramp 0 10 3m 1m` | `ramp 0 10 1m 3m` |
| E0270 | Wrong number or kind of arguments of `.stim`, or a profile name in several libraries | `constant 1 2` | `constant 1` |
| E0271 | `.stim` for an instance that is no library part of the circuit | `.stim X9 x constant 1` | `.stim X1 x constant 1` |
| E0272 | Two `.stim` lines for one drive | the line twice | one line |
| E0273 | Measurement file: header, first column that does not fit the analysis, missing rows or unclear column | `time,x` | `time[s],x[V]` |
| E0501 | Charge element without `q` | `type = "charge"` alone | `type = "charge"` and `q = "c * V(p, n)"` |
| E0920 | Rated current that the fuse does not have | `rating_a=23` for `generic_fuse_blade_regular` | `rating_a=25` |
| E0922 | Rated current of a fuse not above 0 | `rating_a=0` | `rating_a=10` |

E0234 comes from the run, not from a file: `<netlist>: error[E0234]: state machine '<instance>': transition loop without
time advance (>1000 transitions at t=<t>)`, exit code 1. E0208 (kind of part not supported) is not used any more.

## Limits

- Element values are constants of the run. Only sources, signals and outputs
  depend on `time`, `V()`, `I()`.
- Parameters are values at 27 degC. `R` (`tc1`, `tc2`), `D` (`eg`, `xti`) and `M` follow the
  [circuit temperature](temperature.md), `Q` and `SW` do not. In a part with a drive in degC no element does.
- `ic` of a capacitor counts only with `uic` and one grounded side.
- MOSFET body and source must be the same node.
