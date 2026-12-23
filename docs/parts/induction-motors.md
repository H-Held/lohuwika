# Induction motors

`generic_motor_ac_3ph` (three phases) and `generic_motor_ac_1ph` (main and auxiliary winding), LoHuWiKa#231.
Rules of all motor parts: [library.md](../api/library.md#motors).

## Three phases

```spice
* 400 V, 50 Hz, order u, v, w: the motor turns forward
Vu u 0 sin(0 326.6 50 0 0 0)
Vv v 0 sin(0 326.6 50 0 0 -120)
Vw w 0 sin(0 326.6 50 0 0 120)
X1 u v w generic_motor_ac_3ph inertia=0.02
.stim X1 load_torque steps 0:0 0.4:40
.tran 0.1m 1 uic
```

- Star with an open star point. `+delta` puts the windings between the terminals: u-v, v-w, w-u. All parameters stay
  those of one winding, so a motor in delta needs a line voltage smaller by sqrt(3).
- `i_u`, `i_v`, `i_w` are the currents into the terminals, also with `+delta`. `i_sa`, `i_sb`, `psi_*` belong to the
  windings.

## One phase

```spice
* 230 V, 50 Hz; the current behind the capacitor leads, so the auxiliary winding is reversed
V1 a 0 sin(0 325.3 50)
C1 a c 20u
X1 a 0 0 c generic_motor_ac_1ph t_load=0.5
.tran 0.1m 1 uic
```

- Pins `m1 m2 a1 a2`. The motor turns forward when the current of the auxiliary winding lags the one of the main winding.
- The capacitor is not inside. Without it, or with an open auxiliary winding, there is no torque at standstill.
- `turns_ratio` = effective turns of the auxiliary winding / main winding. `r_aux` and `l_aux` are the real values of
  the auxiliary winding, not referred to the main winding.

## Parameters

| Parameter | Unit | Content |
|---|---|---|
| `r_s`, `l_ls` | Ohm, H | Resistance and leakage inductance of a stator winding (1ph: of the main winding) |
| `r_r`, `l_lr` | Ohm, H | Rotor, referred to that winding |
| `l_m` | H | Magnetizing inductance; with three phases the one of the equivalent circuit |
| `pole_pairs` | 1 | Synchronous speed `2 pi f / pole_pairs` |
| `f_line` | Hz | Only for the signal `slip`; set it to the frequency of the supply |
| `inertia`, `friction`, `t_load` | | As in all motor parts; drive `load_torque` up to 1000 N*m (1ph: 100 N*m) |

The default values are round estimates, not those of a real motor.

## Signals

| Column | Unit | Content |
|---|---|---|
| `speed`, `rpm`, `angle` | rad/s, rpm, rad | Shaft; `angle` starts with 0 at time 0 |
| `slip` | 1 | `1 - pole_pairs * speed / (2 pi f_line)`: 1 at standstill, above 1 backwards |
| `torque_el`, `torque_load` | N*m | Air gap; `t_load + load_torque` |
| `i_u`, `i_v`, `i_w` | A | Three phases |
| `i_main`, `i_aux` | A | One phase, positive into `m1` and `a1` |
| `i_sa`, `i_sb`, `i_ra`, `i_rb` | A | Stator and rotor currents of the two axes; `b` is 90 degrees ahead of `a` |
| `psi_sa`, `psi_sb`, `psi_ra`, `psi_rb` | Wb | Flux linkages. The part format has no unit Wb, so the signal has none. With one phase `psi_sb` is the one of the real auxiliary winding |
| `p_el`, `p_mech` | W | Into the terminals; `torque_load * speed` |
| `p_el_main`, `p_el_aux` | W | One phase, both windings |
| `p_loss_cu_s`, `p_loss_cu_r`, `p_loss_fric` | W | Stator, rotor, viscous friction |
| `efficiency` | % | `p_mech / p_el`, 0 below 1 nW |

## Use

- **Start with `uic`.** An operating point is a motor at the direct voltage of time 0: very large currents.
  In the first row of a run with `uic` every signal is 0, also `slip`.
- Steady state is the equivalent circuit: `Z = r_s + j X_ls + (j X_m || (r_r / s + j X_lr))`, torque
  `3 |I_r|^2 (r_r / s) / w_sync`, with two windings the factor 2.
- `p_el = p_loss_cu_s + p_loss_cu_r + p_loss_fric + p_mech` in steady state. The single-phase motor pulsates with twice
  the supply frequency, so take means over whole periods, also for `efficiency`.
- The load is active. Above the breakdown torque it turns the motor backwards, faster and faster.
- Not modelled: saturation, iron losses, skin effect in the rotor bars, harmonics, heat.
