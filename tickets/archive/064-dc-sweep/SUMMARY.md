# 064 - Summary

- Result: `.dc <source> <start> <stop> <incr> [<source2> ...]` sweeps V and I sources, `param <name>`
  and `temp`; `.meas dc` measures over it. Docs: [docs/api/dc-sweep.md](../../../docs/api/dc-sweep.md)
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `0b076cb`, `tickets/064-dc-sweep/PROGRESS.md`

## Decisions

- 2026-12-22: a point starts from the solution of the point before and uses the steps of `.op`. A
  point that fails is tried again with 1 pF from every node to ground. Without it a Schmitt trigger
  without capacitance fails at its threshold.
- 2026-12-22: every switch follows its control voltage in a sweep. `.op` leaves the switches of a
  netlist in their start state; a transfer curve would be wrong then.
- 2026-12-22: `.dc temp` runs and warns that the models do not depend on the temperature.
- 2026-12-22: `.dc` and `.tran` in one netlist are an error, because `run` writes one CSV.
- 2026-12-22: `.meas dc` reads the curve along the rising value and needs a single source.
  `when <signal> val=<v> rise=<n>` has the syntax of `trig`.
- 2026-12-22: ratings and part limits are not checked in a sweep. A notice says so. I-V curves often
  go beyond the limits on purpose, and `min_time` has no meaning there.
- 2026-12-22: E1043 also for an unknown parameter. E1041 has the reason of the solver in brackets.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test dc_sweep` (C1 to C12) | `16 passed; 0 failed` |
| C13 | not run: LoHuWiKa#218 is not on `dev` |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2217 passed 0 failed 16 ignored (batch of 085 219 064 150 011) |

## Test changes

- TC-064-1: `unsupported_directive_is_rejected` uses `.ac` instead of `.dc`.

## Open points

- C13 belongs to LoHuWiKa#218 now.
- `.op` shows the switches of the netlist in their start state, not in the state of their control
  voltage.
