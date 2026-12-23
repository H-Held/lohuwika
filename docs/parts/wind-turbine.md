# Wind turbine

`generic_wind_turbine` (LoHuWiKa#237): rotor with fixed blades, gear and permanent-magnet generator with a DC output at
the pins `p` and `n`. All values are assumed round numbers of a small turbine, not from a data sheet. Part file:
[generic_wind_turbine.toml](../../library/parts/sources/generic_wind_turbine.toml).

```spice
* Wind of 8 m/s that rises to 12 m/s, battery of 24 V
X1 a 0 generic_wind_turbine +rectifier
.stim X1 wind_speed ramp 8 12 60 70
R1 a b 0.1
V1 b 0 24
.tran 0.1 120
```

## Model

With R = `rotor_diameter` / 2, wind speed v and rotor speed w:

- **Rotor:** `tsr = w * R / v`, `cp = cp_max * (1 - ((tsr - lambda_opt) / lambda_width)^2)`, at least 0,
  `p_aero = 0.5 * air_density * pi * R^2 * v^3 * cp`. `cp_max` is at most 0.593 (Betz limit).
- **Start:** below `tsr` 0.5 the torque goes in a straight line to `cq_start * 0.5 * air_density * pi * R^3 * v^2` at
  standstill. `cp` then is the value that belongs to this torque. A curve with `lambda_width` below `lambda_opt - 0.5`
  is 0 at `tsr` 0.5: that rotor does not start.
- **Speed:** `inertia * dw/dt = torque_aero - k_e * gear_ratio * i_out - friction * w`. With the default values it takes
  minutes to settle.
- **Generator:** `v_out = k_e * gear_ratio * w - r_gen * i_out - l_gen * di/dt`.
- **`+rectifier`:** ideal diode with the drop `v_diode` (0.8 V) in series. Without it a battery at the output drives the
  generator as a motor when the wind is weak.
- **`+power_limit`:** `p_aero` is at most `p_rated` (500 W). The generator still loads the rotor as before.

Every run starts with `speed_start` (0 rad/s), also `.op` and every point of `.dc`: an operating point is not the
steady state. Use `.tran` until the speed settles, or a small `inertia`.

## Columns

| Column | Meaning |
|---|---|
| `s(x1.wind_speed)` | the drive in m/s ([`.stim`](../api/library.md#driving-quantities)), 0 to 60, default 8 |
| `s(x1.tsr)`, `s(x1.cp)` | tip speed ratio and power coefficient |
| `s(x1.p_aero)`, `s(x1.torque_aero)` | power from the wind in W, torque in N*m |
| `s(x1.torque_wind)` | the torque without `power_limit` |
| `s(x1.speed_rotor)`, `s(x1.rpm)` | speed of the rotor in rad/s and in 1/min |
| `s(x1.v_out)`, `s(x1.i_out)`, `s(x1.p_gen_elec)` | output, positive while the turbine delivers |
| `s(x1.p_loss_gen)`, `s(x1.p_friction)` | losses in W |
| `s(x1.e_out_wh)` | energy out of the terminals since time 0 in Wh |

At a constant speed `p_aero = p_gen_elec + p_loss_gen + p_friction`. Else the difference changes the energy
`inertia * w^2 / 2` of the rotor and `l_gen * i_out^2 / 2` of the winding.
