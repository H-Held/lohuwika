# 113 - Live analysis while placing - Eval

## Setup

`cargo build --release --locked`. Test board with 200 parts and decoupling,
crossings and kelvin config; a test helper rewrites the board file to move a
part.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | start `lohuwika live`, move C5 by 3 mm (file rewrite) | `layout` lines for each check within 1 s; decoupling distance of C5 changed by 3 mm ±0.05 |
| C2 | R1 | negative | rewrite the board with identical content | no new lines (no change detected) |
| C3 | R2 | negative | `--checks foo` | exit 2, `error E1421: unknown live check 'foo'` |
| C4 | R3 | positive | `--netlist` with `[[live.param]]` trace resistance, `--mc 100`; make the trace longer | new `mc_stats` with higher mean drop |
| C5 | R3 | negative | `[[live.param]]` element `R99` | exit 1, `error E1422: live param element 'R99' not in netlist` |
| C6 | R4 | positive | two moves 500 ms apart (longer than the 300 ms debounce) while the MC of the first runs longer than 2 s | lines of the first `board_rev` stop within 200 ms after the second change is seen; final lines only for the second |
| C7 | R4 | negative | single move | its results complete (not cancelled) |
| C8 | R5 | positive | every line | has `board_rev`, rising |
| C9 | - | negative | board file locked for 500 ms by the helper | error line with `E1420`, watching continues, next change processed |
| C10 | R1 | positive | with the eda#004 event channel (when available, else skipped with reason in SUMMARY) | events trigger the reruns without file save |
| C11 | R5 | negative | test helper: view logic given rev 4 then rev 3 | rev 3 lines ignored by the reference consumer in the test |

## Required tests

- `all`

## Done when

- All checks pass (C10 per its condition); docs and CHANGELOG (Y).
