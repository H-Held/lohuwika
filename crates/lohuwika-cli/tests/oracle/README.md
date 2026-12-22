# Oracle data of the CLI tests

Protected files ([WORKFLOW](../../../../docs/WORKFLOW.md#protected-files),
[TESTING](../../../../docs/TESTING.md#oracle-data)). Change only with Henry's decision.

## Generic models with exact targets (LoHuWiKa#212)

Tests: `crates/lohuwika-cli/tests/generic_targets.rs`. Netlist templates:
`crates/lohuwika-cli/tests/data/generic_targets/`.

| File | Content |
|---|---|
| `generic_targets.json` | rules (tolerances, run settings), parameter sets, targets |
| `generic_targets.py` | writes `generic_targets.json` from the formulas below; standard library only, never reads a simulator result |

Regenerate: `python3 generic_targets.py > generic_targets.json` in this folder. DC targets in
exact rational arithmetic, rounded once. The test code computes every formula again and
checks it against the stored target (`formula_check_rel` = 1e-12 relative), so a typo in one
of them fails.

Runs: `lohuwika run --library library --format bin` (every bit; the CSV keeps 10 digits).
Overrides as instance parameters in the netlist, values written with Rust `{:e}`.

### Parts and formulas

`generic_opamp` (`opamp`): `v_target = a_ol V(inp, inn) + (V(vpos) + V(vneg)) / 2`, low pass
`tau_ol = a_ol / (2 pi gbw)`, output `limit(v_target, V(vneg) + v_headroom, V(vpos) - v_headroom)`
behind `r_out` (`library/parts/generic_opamp.toml`). Supplies symmetric in R1, R2: middle term 0.
Sets: `s1_default` (part defaults), `s2_fast`, `s3_rail_to_rail` (`r_out` = 0,
`v_headroom` = 0), `s4_limit` (`a_ol` = 1, `gbw` = 1 Hz: minimum of both).

| Case | Circuit | Target | Derivation |
|---|---|---|---|
| `inverting` (R1) | `Vin` - `Rin` - `inn`, `Rf` from `out` to `inn`, `inp` = 0, `.op` row | `Vout = -(A0 Rf - r_out) / (A0 Rin + Rin + Rf + r_out) Vin` | Source `E = -A0 Vn` behind `r_out`; `Rf + r_out` divider: `Vn = Vin (Rf + r_out) / (Rin (1 + A0) + Rf + r_out)`; `Vout = Vn + (E - Vn) Rf / (Rf + r_out) = Vn (r_out - A0 Rf) / (Rf + r_out)` |
| `buffer` (R2) | `out` tied to `inn`, `Vin` DC, `.tran ... uic` (state 0 at t = 0) | `y = V_inf (1 - e^(-t/tau))`, `V_inf = Vin A0 / (1 + A0)`, `tau = A0 / ((1 + A0) 2 pi gbw)` | No current in `r_out`, so `Vout = v`. `tau_ol dv/dt = A0 (Vin - v) - v`: first order, pole `(1 + A0) / tau_ol` |
| `rail` (R3) | `inp` = +-`vd`, `inn` = 0, outputs unloaded, supplies 12 V, -5 V | `high = vpos - v_headroom`, `low = vneg + v_headroom` | `A0 vd` beyond both limits for every set (checked in the script); no output current, so no drop in `r_out` |

`generic_resistor` (`resistor_divider`): `v` - SPICE resistor `r1` - `mid` - part with
`resistance` = `r2` to ground: `V(mid) = v r2 / (r1 + r2)`. Only one part instance: with two, a
common factor on `resistance` cancels. Set `d3_limit`: `r2` = 1 uOhm (minimum).

`generic_inductor` (`inductor_step`): `v` - `rs` - `p`, part with `dcr` (feature on by default),
`uic` (current 0). `L di/dt = v - (rs + dcr) i`: `V(p) = v dcr / R + (v rs / R) e^(-t/tau)`,
`R = rs + dcr`, `tau = inductance / R`. Set `l3_limit`: `dcr` = 1 uOhm (minimum).

`generic_capacitor` (`capacitor_esr_step`): `+esr`, `uic` (charge 0). `C dvc/dt = (v - vc) / R`,
`R = rs + esr`; `V(p) = v - rs i`: `V(p) = v - (v rs / R) e^(-t/tau)`, `tau = R capacitance`
(jump to `v esr / R` at t = 0+). Set `c3_limit`: `esr` = 1 uOhm (minimum).
`rs` = 10 Ohm, as large as `esr` of `c2`: an `esr` wrong by 1 % misses the limit.

`generic_capacitor` (`capacitor_initial`): no ESR (capacitor to ground), `v_initial` with `uic`:
`V(p) = v + (v_initial - v) e^(-t/tau)`, `tau = rs capacitance`.

`generic_switch` (`switch_states`): current `i` into the switch, control +-`v_control` (far
beyond threshold and hysteresis): closed `V = i r_on`, open `V = i r_off`. Set `w2_limit`:
both at their minimum.

### Tolerances

- **DC** (`dc_rel_limit` = 1e-9 relative, R1, R5): operating point, row t = 0 of the transient (same values as `.op`). The operating point puts 1e-12 S
  from every node to ground (`OP_LEAK`, `crates/lohuwika-core/src/sim/circuit/transient.rs`;
  example in `docs/api/operating-point.md`). Relative effect at most 1e-12 S times the node
  resistance. All node resistances are at most 100 Ohm: at most 1e-10, a tenth of the limit.
- **Rail** (`rail_abs_limit` = 1e-12 V, R3): every transient row t > 0. Not the `.op` row: its
  leak is a load, 1e-12 S x 10.5 V x 50 Ohm = 5e-10 V in `r_out`; R3 asks for no load.
- **Step** (R2, R5): step-size rule of LoHuWiKa#082 R3 (082 not merged; same rule here). For a
  probe `y = y_inf + k e^(-t/tau)` of a first-order linear circuit, largest step `h` (`tmax`):

  `limit(t) = (h^2/12 (h/tau + 1 - e^(-t/tau)) + h^2/2) |k| / tau^2 + reltol |y(t)| + abstol`

  Derivation: the constant part is exact for both methods (linear solution). Exponential part:
  one trapezoid step of `z = h_k/tau` misses by at most `z^3/12` of the current amplitude, with
  amplification `|(1 - z/2) / (1 + z/2)| <= 1`, so errors add at most. Sum:
  `h^2/12 |k|/tau^3 sum h_k e^(-t_(k-1)/tau) <= h^2/12 |k|/tau^2 (h/tau + 1 - e^(-t/tau))`.
  Backward-Euler start step (first step after t = 0, `transient.rs`): `|e^(-z) - 1/(1 + z)| <=
  z^2/2`, at most `h^2/2 |k|/tau^2`. Plus `reltol |y| + abstol` of the run (082 R3: step and
  Newton control). The probe is an affine function of the state, so `k` of the probe carries
  the factor. Runs: `stop` = `stop_in_tau` tau = 5 tau, `tmax` = stop / `points` = stop / 250,
  so at least `min_points` = 200 rows; `.options reltol=1e-4 abstol=1e-9` from the rules.

### Negative checks

- `wrong_result_factor` = 1.001: engine result times 1.001 is rejected (DC, R1, R5).
- `wrong_tau_factor` = 1.01: target with tau times 1.01 is rejected (R2, R5). Margin: such a
  curve differs by up to 0.0037 |k| (at t = tau), the limit there is below 5e-4 |k| for every set.
- Rail target without headroom; target of another parameter set; unknown override (E0201);
  value below the minimum (E0202).

Failure line (R7): `TARGET: <part>: <case>: param=<set>[<values>], t=<s>, want=<x>, got=<y>,
limit=<z>`.
