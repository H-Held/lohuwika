# 087 - Trace redaction: `Authorization` values and home paths inside other paths - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `Redactor::new(None).text("Authorization: Basic abc")` | redacted value |
| C2 | R1 | negative | `text("Authorisation: x")` | unchanged |
| C3 | R2 | positive | home `/home/al`: `text("/home/al/x")`, `text("cfg=/home/al/x")` | `~/x`, `cfg=~/x` |
| C4 | R2 | negative | home `/home/al`: `text("/tmp/home/al/x")`, `text("/srv/home/al")` | unchanged |
| C5 | R3 | positive | unit tests per prefix | one test per prefix of the list |
| C6 | R2 | positive | home `/home/al`: `text("err\n/home/al/x")`, the same with a tab, `text("file:///home/al/x")`, `text("-I/home/al/inc")`; home `C:\Users\al`: `text("\\?\C:\Users\al\x")` | home replaced by `~` in every case, `al` no longer present |
| C7 | R3 | negative | `text("sk")`, `text("Authorisation: x")` | unchanged |

## Required tests

- `all`

## Done when

- All checks pass, all existing tests unchanged and green.
