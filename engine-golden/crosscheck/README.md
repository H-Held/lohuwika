# Cross-check of the 4 golden cases of TC-137-1 (LoHuWiKa#214)

The reference files of these cases come from the Rust engine
([TEST_CHANGES.md](../../docs/TEST_CHANGES.md), TC-137-1). This folder holds a second reference
that no simulator made. Protected files, see
[TESTING.md](../../docs/TESTING.md#oracle-data). Test:
`crates/lohuwika-core/tests/golden_crosscheck.rs`, for the golden files and for a new engine run.

| Case | Method | Reason |
|---|---|---|
| `models_switch` | analytic | resistors and one switch: voltage divider per switch state |
| `models_switch_timing_fixed` | analytic | the same |
| `models_gate_driver_load` | analytic | resistors and one driver: voltage divider per state |
| `models_gate_driver_gate` | analytic | one RC, first order: one exponential per driver state |

No case needs ngspice.

`crosscheck.py` writes `crosscheck.txt`: `case <name> <largest step> <method>`, then per node
`phase <node> <start> <y_inf> <k> <tau>`, valid until the next phase of that node:
`y(t) = y_inf + k e^(-(t - start) / tau)`, `tau` = 0: constant.

## Derivation

- **`models_switch`**: `V(OUT) = V R_sw / (R + R_sw)`, `V` = 10 V, `R` = 1 kOhm, `R_sw` = 1 Ohm
  closed, 1 MOhm open. Closes at 2.5 V + 0.5 V = 3 V on the ramp 0 to 5 V in 100 us: 60 us. Opens at
  2 V on the ramp down: 160 us.
- **`models_switch_timing_fixed`**: `V(o) = V R / (R + R_sw)`, 1 V, 1 kOhm, 1 mOhm or 1 GOhm. Closes at
  0.5137 V on the ramp 0 to 1 V in 1 ms: 513.7 us.
- **Gate driver**: input rises 0 to 3.3 V in 1 ns from 1 us, falls from 6.001 us. Threshold 1.6 V.
  Output high at 1 us + (1.6 / 3.3) ns + 20 ns, low at 6.001 us + (1 - 1.6 / 3.3) ns + 40 ns.
- **`models_gate_driver_load`**: high `12 V 7 / (7 + 7)` = 6 V, low 0 V.
- **`models_gate_driver_gate`**: `tau = (7 + 15) Ohm 2 nF` = 44 ns. `V(G) = V_t + (V_0 - V_t) e^(-t/tau)`,
  `V_t` = 12 V or 0 V. After 5 us = 114 tau the start value of the next phase is `V_t` exactly
  (e^-114 = 3e-50). `V(OUT) = V_t + (V(G) - V_t) 7 / 22`.

## Tolerance

`limit(t) = abs_v + |k| s h / (2 tau^2) (1 + h/tau)^(-s/h) + |k| d / tau`, with `s = t - start`,
`h` the largest step, `d` the distance of the event times. For `tau` = 0 only `abs_v`.

- **Backward Euler term:** after steps `z_i = h_i / tau`, the numeric factor is `P = prod 1 / (1 + z_i)`,
  the exact one `e^(-sum z_i)`. `0 <= P - e^(-sum z_i) = P (1 - e^(-sum (z_i - ln(1 + z_i)))) <=
  P sum z_i^2 / 2 <= P (h / (2 tau)) (s / tau)`. `ln(1 + z) / z` falls with `z`, so
  `P <= (1 + h/tau)^(-s/h)`. Holds for every step sequence with `h_i <= h`. No free factor.
  Largest value: 0.050 V at `s = tau`, for 12 V.
- **`abs_v`** = 1e-9 V: limit of the golden test. Covers the open leg of the driver model (1 TOhm,
  at most 12 V 22 Ohm / 1 TOhm = 2.6e-10 V).
- **Event times** (LoHuWiKa#214): within `event_steps` = 1 largest step. Values are compared from
  `skip_steps` = 2 largest steps after each phase start.
- **Negative check:** golden values times `wrong_factor` = 1.001 are rejected.

Failure line: `CROSSCHECK: <case>: t=<s>, want=<x>, got=<y>, limit=<z>`.
