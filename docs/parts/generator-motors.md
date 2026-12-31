# Motors as generators

LoHuWiKa#017: three parts that take power from a shaft and give it to the circuit. All default values are assumed round
numbers, not from a data sheet. The rules for signs and losses are those of
[all motor parts](../api/library.md#motors): power into the terminals is positive, so a generator has a negative `p_el`.

| Part | Use |
|---|---|
| [`generic_motor_dc`](../../library/parts/loads/generic_motor_dc.toml) | DC machine with a driven shaft |
| [`generic_motor_bldc_3ph`](../../library/parts/loads/generic_motor_bldc_3ph.toml) | Phase voltages and currents: rectifier, inverter, open phase |
| [`generic_motor_hub_bldc`](../../library/parts/loads/generic_motor_hub_bldc.toml) | Scooter or bicycle at its battery: drive cycles of minutes, regenerative braking |

## `generic_motor_dc` as a generator

```spice
* The shaft turns with 300 rad/s, 4 Ohm at the terminals
X1 a 0 generic_motor_dc r_winding=1.2 k_e=0.03 k_t=0.03 +speed_input
.stim X1 shaft_speed constant 300
R1 a 0 4
.tran 1m 0.1
```

- Drive `shaft_torque` (N*m, -100 to 100): torque that turns the shaft. The speed follows from the torques.
- Feature `speed_input` with the drive `shaft_speed` (rad/s, -5000 to 5000): the shaft has this speed, whatever torque it
  takes. Without the feature `shaft_speed` has no effect.
  A jump of the speed, also one at time 0 with `uic`, gives a large `torque_shaft` in one step. Its size depends on the
  step, use a ramp for the torque of the inertia.
- `torque_shaft`, `p_shaft`: torque and power that the shaft gets from outside. With `speed_input` they contain the
  torque that keeps the speed.
- `mode`: 2 standstill (below 1 mrad/s), 1 generator (`p_el` below -1 mW), else 0.
- Balance: `p_el + p_shaft = p_loss_cu + p_loss_fric + p_loss_extra + p_mech`, else the rest is stored.
- `efficiency` is that of the motor. For the generator use `-p_el / p_shaft`.

## `generic_motor_bldc_3ph`

```spice
* Rectifier with six diodes
X1 u v w generic_motor_bldc_3ph +speed_input
.stim X1 shaft_speed constant 400
Xa u p generic_diode
Xb v p generic_diode
Xc w p generic_diode
Xd 0 u generic_diode
Xe 0 v generic_diode
Xf 0 w generic_diode
R1 p 0 10
.tran 10u 10m 0 10u
```

- Three phases in star; each has `r_phase`, `l_phase` and the back-EMF `k_e * f(angle) * speed`. `emf_shape` is `sine`
  or `trapezoid` (flat top of 120 electrical degrees).
- Drives `shaft_torque`, `shaft_speed` with `speed_input`, and `load_torque`, as for the DC motor.
- Signals: `speed`, `rpm`, `angle`, `torque_el`, `torque_shaft`, `torque_load`, `i_u`, `i_v`, `i_w`, `e_u`, `e_v`, `e_w`,
  `v_ll_uv`, `p_el`, `p_mech`, `p_shaft`, `p_loss_cu`, `p_loss_fric`, `p_loss_extra`, `mode`, `efficiency`.
- They are momentary values. Take the mean over an electrical period, `2 * pi / (pole_pairs * speed)`, before you
  compare powers. `mode` can change within a period.
- `r_core` (1 kOhm) is parallel to each `l_phase`. It stands for eddy currents and damps the ringing with the capacitance
  of the diodes. Its loss is `p_loss_extra`.
- The time steps follow the back-EMF. A run needs thousands of steps per 10 ms: use the hub part for drive cycles.
- The motor does not start by itself, it needs an inverter that follows `angle`. For an averaged motor with its own
  controller use `generic_motor_bldc`.

## `generic_motor_hub_bldc`

```spice
* Ten minutes in the city
Xb b 0 generic_battery_li_nmc cells_series=10 capacity_ah=10 soc_init=0.5
X1 b 0 generic_motor_hub_bldc +cruise
.stim X1 speed_ref_kmh profile urban_scooter_drive
.tran 0.1 600
```

Motor, controller and vehicle in one part, averaged over the switching period and the commutation.

| Drive | Range | Meaning |
|---|---|---|
| `throttle` | -1 to 1 | Share of the bus voltage at the motor; negative drives backwards, 0 lets the vehicle coast |
| `brake` | 0 to 1 | Share of `a_brake_max` (2.5 m/s^2); wins against the throttle |
| `grade` | -30 to 30 | Slope in percent, positive uphill |
| `speed_ref_kmh` | 0 to 60 | Wanted speed with `+cruise`; `throttle` and `brake` then have no effect |

A lever below 0.1 % counts as released.

**Braking.** The motor takes the wanted force as far as its limits allow, the mechanical brake takes the rest. The motor
current is at most:

- `i_regen_max` (15 A),
- what brings `i_bus_charge_max` (8 A) into the battery,
- 0 from `v_bus_regen_max` (42 V) on; the limit falls over `v_regen_taper` (2 V) below it,
- `0.4 * v_emf / r_motor`, close to the highest recovered power. So electrical braking fades out at walking speed.

`regen_active` is 1 while more than 50 mW leave the motor. `regen_limited` is 1 while a limit holds back more than 20 mA.
A throttle that is too small for the speed brakes too, with the same limits. `-regeneration` turns all of it off.
The part does not know the limits of the battery: look at its column `charge_violation` and set `i_bus_charge_max`.

**Columns.**

| Column | Meaning |
|---|---|
| `speed_kmh`, `speed_ms`, `rpm`, `speed`, `distance_m` | Vehicle and wheel (`speed` in rad/s) |
| `i_motor`, `v_motor`, `v_emf`, `torque_motor`, `f_electrical` | Equivalent DC motor; electrical frequency in Hz |
| `i_bus`, `p_bus`, `v_bus` | Battery terminals, negative while energy goes back |
| `p_regen`, `e_regen_wh`, `e_used_wh` | Power and energy into the battery, energy out of the battery |
| `p_quiescent`, `p_loss_conv`, `p_loss_cu` | Electronics, converter, winding |
| `p_mech_wheel`, `p_roll`, `p_drag`, `p_brake_mech` | Wheel, rolling resistance, air, mechanical brake |
| `kinetic_energy_j` | `vehicle_mass * speed_ms^2 / 2` |
| `regen_active`, `regen_limited` | See above |

Balance: `p_bus = p_quiescent + p_loss_conv + p_loss_cu + p_mech_wheel` plus the change of the energy in `l_motor`.
`p_mech_wheel = p_roll + p_drag + p_brake_mech` plus the change of kinetic and height energy.

**Notes.**

- Every run starts with `v_init_kmh` (0), also `.op`: an operating point is not the steady state.
- Below 1 V of bus voltage the controller is off and takes no current, for at least `t_restart` (100 ms).
- The capacitor `c_bus` with `r_bus_esr` lies between the terminals; `i_bus` and `p_bus` do not contain its current.
- When the brake is released, the energy of `l_motor` can pass `i_bus_charge_max` for about `l_motor / r_motor` (1 ms).
- A supply that takes no current back, as a laboratory supply, rises while the vehicle brakes, until
  `v_bus_regen_max` ends it.
- Not modelled: switching, current through the diodes of the bridge when `v_emf` is above the bus voltage (steep
  descent), iron losses, temperature, tyre slip, wind.
