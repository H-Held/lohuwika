# 202 - Summary

- Result: fast mode keeps amplitude and period of all 12 `osc_*` and `lc_*` netlists of suite50 and
  of a lossless tank over 1000 periods within 1 % of the normal mode (worst: 0.42 % amplitude,
  0.098 % period). No code change (R2 not needed). Table: [docs/api/fast-mode.md](../../../docs/api/fast-mode.md)
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `30c25a5`, `tickets/202-fast-mode-oscillator-drift/PROGRESS.md`

## Decisions

- 2026-12-22: R1 counts nodes with at least 10 % of the largest peak-to-peak value of the circuit.
  Over all nodes above 1 mV two results are above 1 %: `v(b23)` of `osc_l2_colpitts_ring`, 9 mV of
  ripple beside tanks with 17 V, 1.2 % at level 2 and 1.5 % at level 3; `v(dc_7_8)` of `lc_l3_pdn_grid`,
  1.1 % at level 3. At `v(b23)` the normal mode itself is 13 % away from a fine run
  (`reltol=1e-6`, tmax / 10). A finer guard would change the output of all passing netlists (R2 forbids it).
- 2026-12-22: no fallback to the normal step, because no netlist needs it.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test fast_drift` (C1, C2) | `9 passed; 0 failed` |
| suite50 `same` | not run: no source file of the program changed |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2069 passed 0 failed 16 ignored |

C2: no netlist drifts today, so the test makes a run that does (10 fixed points per period, period
3.3 % too long) and a tank with 2 % less amplitude. Both are found.

## Open points

- Without the `tmax` of the netlist `osc_l2_colpitts_ring` differs by 11 to 14 % in amplitude,
  `osc_l1_ring_lc` by 2.2 % at level 3, `lc_s3_pdn_small` by 1.8 % at level 3. Documented with the
  advice to give a `tmax`. A ticket is only worth it if somebody needs it.
