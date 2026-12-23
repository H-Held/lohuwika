# 315 - Bug: libraries with the same part but other data files count as identical; `merge` replaces source files - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | the two libraries of B1, both orders, `run` and `merge` | E0123 exact, no result |
| C2 | R1 | positive | two libraries with the same data | as before, W0124 in `merge` |
| C3 | R2 | negative | B6 with `--force` | exact error, source unchanged byte for byte |
| C4 | R3 | positive | `merge` of a file with another encoding, if R4 lets it pass, else of a UTF-8 file with CRLF | same bytes |
| C5 | R4 | negative | B8, `check` | exact code and place |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
