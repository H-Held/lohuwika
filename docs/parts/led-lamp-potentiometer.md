# LED, LED strip, incandescent lamp, potentiometer

Generic parts with signals and drives (LoHuWiKa#234). Power into a part is positive. Drives get their value
with [`.stim`](../api/library.md#driving-quantities).

```spice
* Dimmed strip and a lamp that is switched on cold
V1 vcc 0 PULSE(0 12 0 1u 1u 1 2)
X1 vcc 0 generic_led_strip length=2
.stim X1 dim ramp 0 1 0 0.5
X2 vcc 0 generic_lamp_incandescent p_rated=21
.tran 100u 0.5
```

## `generic_led`

[Part file](../../library/parts/generic_led.toml). Pins `a`, `k`. Without a feature the part behaves as before: `i_s`,
`n_ideality` and `r_series` give the forward voltage.

| Feature | Parameters | Effect |
|---|---|---|
| `datasheet_point` | `v_f` (2.04 V), `i_f` (20 mA) | forward voltage `v_f` at `i_f`; `i_s` has no effect |
| `thermal` | `r_th` (200 K/W), `tc_vf` (-2 mV/K), `droop` (0.005 1/K) | junction at `ambient_temp + p_el * r_th`; voltage and light fall |

- Drive `ambient_temp` (degC, 25): counts only with `thermal`.
- Signals `v_f_now`, `i_f_now`, `p_el`, `temp_junction`, `light_rel` (light relative to `i_f` at 25 degC).
- The junction follows with the time constant `t_junction` (1 ms). With a voltage source and no resistor the current can run away;
  above 300 degC the voltage falls no further.

## `generic_led_strip`

[Part file](../../library/parts/loads/generic_led_strip.toml). New drive `dim` (0 to 1) scales the current, on top of
the parameter `brightness`. Signals `i_total`, `p_total`, `p_led` (LEDs and their series resistors), `p_rail` (copper),
`v_end` and `v_drop_rail`. `v_nominal` must be above `v_knee`, else the run stops with E1472.

## `generic_lamp_incandescent`

[Part file](../../library/parts/controls/generic_lamp_incandescent.toml). Pins `a`, `b`.

- Parameters `v_rated` (12 V), `p_rated` (21 W), `cold_ratio` (12: a cold lamp draws 12 times the rated current),
  `c_th` (0.05 J/K). Drive `ambient_temp` (degC, 20).
- Signals `temp_filament` (K), `resistance`, `current`, `power`, `p_rad`.
- In the operating point the lamp is hot. For the inrush let the supply rise during the run.

## `generic_potentiometer`

[Part file](../../library/parts/controls/generic_potentiometer.toml). Pins `a`, `wiper`, `b`.

- Drive `position` (0 to 1, 0.5): 0 is the wiper at `a`, 1 at `b`.
- Parameters `r_total` (10 kOhm), `r_end` (5 Ohm at each end), `r_wiper` (100 Ohm), `p_rated` (0.25 W), `taper`.
- `taper` is a number: 0 linear, 1 audio `f = (10^(2 x) - 1) / 99`, 2 reverse audio `f = 1 - f_audio(1 - x)`. The
  resistance from `a` to the wiper is `r_total * f + r_end`.
- Signals `fraction`, `r_aw`, `r_wb`, `i_wiper` (into the pin), `v_wiper` (against `b`), `p_total`, `overpower`.
