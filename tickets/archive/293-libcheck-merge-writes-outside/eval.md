# 293 - Bug: `lohuwika-libcheck merge` writes outside of `-o` and replaces files - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | The example above | file of the user unchanged, nothing outside of `-o` |
| C2 | R2 | negative | Output folder with a part file and no `library.toml` | exact text, exit code, file unchanged |
| C3 | R2 | positive | The same with `--force`; an empty output folder | merged |
| C4 | R3 | positive | Library with `../common/x.toml` | result passes `lohuwika-libcheck check`, or exact error |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
