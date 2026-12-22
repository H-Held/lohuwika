# 171 - Summary

- Result: dropped (Henry, 2026-12-22). Nothing built.
- Merged into: -
- Version impact: none

## Decisions

- 2026-12-22: dropped. Why:
  - Normal netlist runs use the compiled solver, which does not call `step_with`. The ticket
    acts only on the general solver: `--cosim`, `--power`, `method=gear`, `--fixed-step`, and
    circuits the compiled solver gives up on.
  - Off by default and no CLI option planned: only the Rust API could switch it on.
  - Gain never measured. R4 needs one full iteration at the end of every step, which costs
    part of it.
  - Changes the Newton loop while 169, 170, 223 and 224 (convergence failures) are open.

## If the general solver gets too slow

Measure first where a `--cosim` run spends its time. Only if device evaluation dominates:
new ticket, with a CLI option.

## Tests

None: no code.

## Test changes

None.
