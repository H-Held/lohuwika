# 270 - Binary result file holds the full local path of the netlist - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | netlist and library in a folder, `--format bin` | the bytes of the file do not hold the folder |
| C2 | R3 | positive | `--reuse` with a new file and one of the old form | same output |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
