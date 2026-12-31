# Hobby servo

`generic_servo_hobby` (LoHuWiKa#233): the width of the pulses at `sig` sets the angle, the supply current follows motion
and torque. Pins `vcc`, `gnd`, `sig`. All values are assumed round numbers, not from a data sheet. Part file:
[generic_servo_hobby.toml](../../library/parts/actuators/generic_servo_hobby.toml).

```spice
* 1.5 ms: 90 deg. From 1 s on a weight turns the servo
V1 vcc 0 5
V2 sig 0 PULSE(0 3.3 0 1u 1u 1.5m 20m)
X1 vcc 0 sig generic_servo_hobby
.stim X1 load_torque steps 0:0.05 1:0.3
.tran 1m 2
```

## Behaviour

- **Pulse:** from the rising to the falling edge, thresholds 1.8 V and 1.4 V. The time is exact, whatever the largest
  step. `pulse_min` (1 ms) is 0 deg, `pulse_max` (2 ms) is `angle_range` (180 deg). Between them the target is
  proportional, outside it is the nearer end. A pulse outside of `pulse_valid_min` to `pulse_valid_max` (0.5 ms to
  2.5 ms) is ignored. Without pulses the last target stays.
- **Motion:** `kp * error` (20/s), at most `speed_max` (300 deg/s). It starts at an error of `deadband` (0.5 deg) and
  ends there. The start angle is `angle_start` (0 deg).
- **Load:** the drive `load_torque` ([`.stim`](../api/library.md#driving-quantities)) pushes towards 0 deg when positive. Up
  to `t_stall` (0.2 N*m) the servo holds and moves as without load. Above, the load turns it up to the end at 0 or
  `angle_range`. `inertia` counts only there.
- **Supply:** `i_idle` (10 mA), plus `i_move_max` (500 mA) times speed over `speed_max`, plus `i_stall` (1 A) times torque
  over `t_stall`. While the load turns the shaft, only the last share counts.
- **Undervoltage:** below `v_min_operate` (4 V) the gears hold the shaft and pulses are not read. The servo starts again
  at 0.1 V more, after `t_restart` (10 ms) at the earliest. A supply that is too weak makes it restart again and again.
- `pulse_min` must be below `pulse_max`, and `pulse_valid_min` below `pulse_valid_max`, else the run stops with E1472.
  The same for an `angle_start` above `angle_range` (LoHuWiKa#310); both may be equal.

## Columns

| Column | Meaning |
|---|---|
| `s(x1.state)` | 0 holding, 1 moving, 2 stalled, 3 unpowered |
| `s(x1.pulse_width)`, `s(x1.pulse_valid)` | last pulse in s, 1 when it was valid |
| `s(x1.angle_target)`, `s(x1.angle)`, `s(x1.error)` | target, angle and their difference in deg |
| `s(x1.speed)` | speed in deg/s |
| `s(x1.torque)` | torque of the servo against the load in N*m |
| `s(x1.i_supply)`, `s(x1.p_supply)` | supply current in A and power in W, positive into the servo |
| `s(x1.p_mech)`, `s(x1.p_loss)` | power into the load and heat in W: `p_supply = p_mech + p_loss` |
| `s(x1.slip)`, `s(x1.t_rise)`, `s(x1.started)`, `s(x1.blocked)` | internal values of the model |

The electrical power has to cover the mechanical one: `v_min_operate` times (`i_move_max` + `i_stall`) must not be below
`t_stall` times `speed_max` in rad/s, else the run stops with E1472 (LoHuWiKa#388). The rule uses `v_min_operate`, because
the supply voltage is not known before the run. A servo for a higher supply voltage needs a fitting `v_min_operate`.
