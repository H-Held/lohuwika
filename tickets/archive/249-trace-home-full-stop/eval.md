# 249 - Trace: home path before a full stop is not shortened - Eval

## Setup

`cargo test --release -p lohuwika-trace`. Home in the unit tests: `/home/al`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `cannot open /home/al.`, `in /home/al. Next`, `(/home/al...)` | `cannot open ~.`, `in ~. Next`, `(~...)`; fails before the fix |
| C2 | R2 | negative | `/home/al.old/x`, `/home/al..old`, `/home/al.7` | unchanged |
| C3 | R1 | positive | `HOME=/home/alx lohuwika --trace <dir> run /home/alx.` | no `/home/alx` in the trace file |
| C4 | R2 | negative | existing tests of 087 | pass unchanged |

## Required tests

- All tests of `lohuwika-trace`, `trace_cli`.

## Done when

- All checks and required tests pass.
