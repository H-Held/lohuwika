# Calculators (`lohuwika calc`)

Quick design values without a netlist. Ticket: LoHuWiKa#069.

```sh
lohuwika calc trace-width --current 2
lohuwika calc divider --vin 12 --vout 3.3 --series E24
lohuwika calc rc --r 1k --c 1u
lohuwika calc led --vs 5 --vf 2 --i 10m --series E12
lohuwika calc via --drill 0.3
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

## Errors

Exit 2, nothing on standard output.

| Case | Text after `lohuwika: ` |
|---|---|
| needed option missing | `error: calc <tool> needs --<option>` |
| value not a number | `error: --<option>: cannot read value '<v>'` |
| value 0 or negative | `error E1080: --<option> must be > 0` |
| `divider`: output not below input | `error E1081: --vout must be below --vin` |
| `led`: supply not above the LED voltage | `error E1082: --vs must be above --vf` |
| `rc`: three values | `error: calc rc takes only two of --r, --c, --f` |
| other series | `error: --series needs E12, E24 or E96` |
| result not a finite number | `error: calc <tool>: result out of range` |

- **E1080 explained:** a current, resistance, length or time of 0 or below has no meaning here.
- **E1081 explained:** a divider only lowers a voltage. For a higher one use a boost converter.
- **E1082 explained:** without voltage left for the resistor no current flows in the LED.
