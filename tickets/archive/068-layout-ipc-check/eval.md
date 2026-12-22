# 068 - Layout: IPC-2221 trace width check - Eval

## Setup

`cargo build --release --locked`. Test boards of 036 in `crates/lohuwika-layout/tests/data/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3 | positive | straight outer track 1 mm, 35 µm, 2 A, `--ipc-check --json` | `current_a` 2.000 ±1 %, `required_mm` equals hand value (k 0.048, ΔT 10) ±0.01 mm |
| C2 | R1 | positive | same on inner layer | `required_mm` uses k 0.024 |
| C3 | R2, R3 | negative | track 0.2 mm with 2 A | finding text exact as R2, `ok` false |
| C4 | R4 | negative | C3 with `--strict` | exit 3 |
| C5 | R4 | positive | C3 without `--strict` | exit 0, finding listed |
| C6 | R5 | positive | grep: 035 and 069 call the same function (if merged) | one definition |
| C7 | R1 | negative | `--delta-t 0` | exit 2, `error E0960: --delta-t must be in (0, 100] K` |
| C8 | - | negative | board without copper thickness | warning line, 35 µm used |
| C9 | - | negative | `--strict` alone | exit 2, `--strict needs --ipc-check` |
| C10 | R2 | positive | track 3 mm with 2 A | no finding, `ok` true |
| C11 | R5 | negative | temp copy: change k in the shared function | tests of 035 and 069 (if merged) fail |
| C12 | R6 | positive | link check `docs/api/layout.md` | all links valid |
| C13 | R6 | negative | temp copy of `docs/api/layout.md` with one broken link, link check | check fails and names the link |

## Required tests

- `all`

## Done when

- All checks pass, 036 results unchanged.
