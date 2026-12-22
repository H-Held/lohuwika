# 251 - HTML report shows the folder of included files - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | error in `inc.lib` beside the netlist, `--report html` | page shows `inc.lib:3`, not the folder; the test fails before the fix |
| C2 | R1 | positive | error in `sub/inc.lib` | page shows `sub/inc.lib` |
| C3 | R1 | positive | error in a part of a `--library` folder | page shows the last part of the library folder, not the folders above |
| C4 | R2 | positive | included file elsewhere below the home folder | page shows `~/` |
| C5 | R3 | negative | same runs, standard error and `--report json` | whole paths as before |

## Required tests

- all

## Done when

- All checks pass.
