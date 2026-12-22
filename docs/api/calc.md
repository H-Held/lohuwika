# Calculators (`lohuwika calc`)

Quick design values without a netlist. Tickets: LoHuWiKa#069, LoHuWiKa#111.

```sh
lohuwika calc trace-width --current 2
lohuwika calc divider --vin 12 --vout 3.3 --series E24
lohuwika calc rc --r 1k --c 1u
lohuwika calc led --vs 5 --vf 2 --i 10m --series E12
lohuwika calc via --drill 0.3
lohuwika calc wire --current 10 --length 5 --max-drop 3% --voltage 12 --round-trip
lohuwika calc awg --awg 12
lohuwika calc shunt --current 10 --range 50m
lohuwika calc ripple --vin 12 --vout 5 --f 500k --l 10u
lohuwika calc decap --i-step 1 --dv 50m --t 1u
```

- **Values:** `4700`, `4.7k`, `4k7`, `4R7`, `100n`, `1e-6`. Suffixes: `p`, `n`, `u` (or `µ`), `m`,
  `R` (1), `k` (or `K`), `M`, `G`. `M` is mega, `m` is milli. Not as in a SPICE netlist, where
  `M` is milli.
- **Text output:** 4 significant digits, SI prefix. `Ohm`, `um` and `mm2` stand for Ω, µm, mm².
- **`--json`:** one line, same values with all digits, no prefix. Unit in the key (`r_ohm`,
  `tau_s`). Key `tool` names the calculator.
- An option given twice: the last one counts.

## `trace-width`

`A = (I / (k · ΔT^0.44))^(1 / 0.725)` in mil², width = A / copper thickness.
`k` = 0.048 outer layer, 0.024 inner layer. Source: IPC-2221, formula of the current-carrying
capacity charts.

| Option | Meaning | Default |
|---|---|---|
| `--current` | current, A | needed |
| `--delta-t` | temperature rise, K | 10 |
| `--copper-um` | copper thickness, µm | 35 |
| `--inner` | inner layer | outer |

JSON: `current_a`, `delta_t_k`, `copper_um`, `layer`, `area_mm2`, `width_mm`.

Limits: one straight trace, no planes, no neighbour traces. IPC-2221 is conservative.

## `divider`

`V_out = V_in · R2 / (R1 + R2)`. Tries every pair of the series and takes the smallest error.
Series: `E12`, `E24` (default), `E96` of IEC 60063. The larger resistor is between 10 kΩ and
100 kΩ. Both resistors times the same power of ten give the same voltage.

JSON: `vin_v`, `vout_target_v`, `series`, `r1_ohm`, `r2_ohm`, `vout_v`, `error_percent`.

Limits: no load at the output, no resistor tolerance.

## `rc`

`τ = R · C`, `f = 1 / (2π · R · C)` (−3 dB). Give two of `--r` (Ω), `--c` (F), `--f` (Hz).

JSON: `r_ohm`, `c_f`, `tau_s`, `f_hz`.

## `led`

`R ≥ (V_s − V_f) / I`: next series value up. Then `I = (V_s − V_f) / R` and `P = I² · R` in the
resistor. `--series` as in `divider`.

JSON: `vs_v`, `vf_v`, `i_target_a`, `r_exact_ohm`, `series`, `r_ohm`, `i_a`, `p_w`.

Limits: the LED voltage is constant.

## `via`

Ring area `A = π · (r_o² − r_i²)`, `r_o` = drill / 2, `r_i` = `r_o` − plating (solid when the plating
fills the hole). Resistance `h / (σ · A)` at 20 °C, σ = 5.96e7 S/m, as in
[`layout dc`](layout.md). Current: IPC-2221 with ΔT = 10 K and `k` = 0.024 (inner layer,
conservative, assumed).

| Option | Meaning | Default |
|---|---|---|
| `--drill` | drill diameter, mm | needed |
| `--plating-um` | plating of the barrel, µm | 25 |
| `--length-mm` | length, mm | 1.6 |

JSON: `drill_mm`, `plating_um`, `length_mm`, `area_mm2`, `r_ohm`, `delta_t_k`, `current_a`.

## `wire`

`ΔV = I · ρ · l / A`, `ρ = ρ_20 · (1 + α · (T − 20 °C))`, `P = I · ΔV`. Takes the smallest standard
cross-section that keeps the drop, and separately the thinnest AWG size that keeps it.

**Checks the voltage drop only, not the heating.** A short wire can keep the drop and still get too
hot. Compare the current with the ampacity table for your cable and its installation.

| Option | Meaning | Default |
|---|---|---|
| `--current` | current, A | needed |
| `--length` | length of the cable, m | needed |
| `--max-drop` | allowed drop, V, or `3%` of `--voltage` | 3 % of `--voltage` |
| `--voltage` | supply voltage, V | needed for a drop in % |
| `--material` | `cu` or `al` | `cu` |
| `--temp` | conductor temperature, °C, −50 to 200 | 20 |
| `--round-trip` | current goes and returns: twice the length | off |

| Material | ρ at 20 °C, Ω·mm²/m | α, 1/K |
|---|---|---|
| `cu` | 0.017241 (IEC 60028, 100 % IACS) | 0.00393 |
| `al` | 0.02826 | 0.00403 |

Cross-sections: 0.5 to 240 mm² of IEC 60228, and 0.14, 0.25, 0.34 mm².

JSON: `current_a`, `length_m` (both ways with `--round-trip`), `max_drop_v`, `material`, `temp_c`,
`alpha_per_k`, `area_mm2`, `drop_v`, `drop_percent` (only with `--voltage`), `p_w`, `awg` (text, `none`
when 4/0 is too thin), `awg_area_mm2`, `awg_drop_v`, `awg_p_w` (not with `none`), `checked`.

## `awg`

`d = 0.127 mm · 92^((36 − n) / 39)` (ASTM B258), `A = π / 4 · d²`, resistance per metre of copper at
20 °C. `--awg` takes `4/0` to `1/0` and `1` to `40`. `--mm2` gives the nearest size, `none` outside
that range; diameter and resistance belong to the given area.

JSON: `awg` (text), `diameter_mm`, `area_mm2`, `r_ohm_per_m`.

Limits: solid round wire. A stranded wire of the same area is thicker.

## `shunt`

`R = V / I`, `P = V · I`, rating = `P` · margin. Then the next series value below: the voltage stays
inside the range.

| Option | Meaning | Default |
|---|---|---|
| `--current` | current at full scale, A | needed |
| `--range` | voltage at full scale, V | needed |
| `--power-margin` | rating over power, at least 1 | 2 |
| `--series` | as in `divider` | E24 |

JSON: `current_a`, `range_v`, `r_exact_ohm`, `p_w`, `rating_w`, `series`, `r_ohm`, `v_v`.

Limits: shunts are often sold in values outside the E series, such as 5 mΩ. `r_exact_ohm` is the
value to look for first.

## `ripple`

Buck converter: `ΔI = (V_in − V_out) · D / (f · L)`, `D = V_out / V_in`. `ΔI` is peak to peak. Give
`--l` (H) or `--ripple` (A), the other one is the result.

JSON: `vin_v`, `vout_v`, `f_hz`, `duty`, `l_h`, `ripple_a`.

Limits: ideal switches, continuous current, constant inductance.

## `decap`

`C = I · t / ΔV`: the capacitor alone carries the step for the time `t`. With `--f-max` and `--esl`
also `f_res = 1 / (2π · √(ESL · C))`. Above `f_res` the capacitor acts as an inductor: `below f-max`
means that it does not cover the whole range, so add smaller ones in parallel.

JSON: `i_step_a`, `dv_v`, `t_s`, `c_f`, and with both options `f_max_hz`, `f_res_hz`, `resonance`
(`at least f-max` or `below f-max`).

Limits: no ESR, no loss of capacitance under DC voltage. A ceramic capacitor can lose more than half
of it.

## Errors

Exit 2 (`E1390`: exit 1), nothing on standard output.

| Case | Text after `lohuwika: ` |
|---|---|
| needed option missing | `error: calc <tool> needs --<option>` |
| value not a number | `error: --<option>: cannot read value '<v>'` |
| value 0 or negative | `error E1080: --<option> must be > 0` |
| `divider`: output not below input | `error E1081: --vout must be below --vin` |
| `led`: supply not above the LED voltage | `error E1082: --vs must be above --vf` |
| `rc`: three values | `error: calc rc takes only two of --r, --c, --f` |
| `wire`: 240 mm² is too thin | `error E1390: no standard cross-section up to 240 mm² meets the drop of <v> V` |
| `wire`: drop in % without a voltage | `error E1391: --max-drop in % needs --voltage` |
| `wire`: no limit for the drop | `error: calc wire needs --max-drop or --voltage` |
| `wire`: other material | `error: --material needs cu or al` |
| `wire`: temperature | `error: --temp needs a value from -50 to 200` |
| `awg`: other size | `error: --awg needs a size from 4/0 to 40, got '<v>'` |
| `awg`: both values | `error: calc awg takes only one of --awg, --mm2` |
| `shunt`: margin below 1 | `error: --power-margin must be at least 1` |
| `ripple`: output not below input | `error E1392: buck needs --vout below --vin` |
| `ripple`: both values | `error: calc ripple takes only one of --l, --ripple` |
| `decap`: one of the two options | `error: calc decap needs --esl with --f-max` |
| other series | `error: --series needs E12, E24 or E96` |
| result not a finite number | `error: calc <tool>: result out of range` |

- **E1080 explained:** a current, resistance, length or time of 0 or below has no meaning here.
- **E1081 explained:** a divider only lowers a voltage. For a higher one use a boost converter.
- **E1082 explained:** without voltage left for the resistor no current flows in the LED.
- **E1390 explained:** allow a larger drop, shorten the cable, raise the voltage or lay several
  wires in parallel.
- **E1391 explained:** a percentage needs the voltage it refers to.
- **E1392 explained:** a buck converter only lowers a voltage.
