# 360 - Resistance and inductance of every trace in the simulation, switchable - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `.board` with `parasitics=full`, straight trace 50 mm x 0.5 mm | R within 1 %, L within 2 % of the closed formula |
| C2 | R1 | negative | `parasitics=yes` | error names the four words, exit 1 |
| C3 | R2 | positive | all golden and example netlists with `parasitics=off` | output byte-identical to a run without the word |
| C4 | R2 | negative | the same comparison with `full` on a board with a long trace | comparison reports a difference |
| C5 | R3 | positive | T-shaped net with 3 pads, load step at one pad | voltage at each pad within 1 % of the hand calculation |
| C6 | R3 | negative | load moved to another pad | result differs by the resistance of the branch |
| C7 | R4 | positive | chain of 20 tracks | one R and one L; at 1 MHz within 1 % of the unmerged chain |
| C8 | R4 | negative | chain with a pad in the middle | not merged over that pad |
| C9 | R5 | positive | table of the example board | every net is listed once with values or a reason |
| C10 | R5 | negative | net of a zone | `zone, ideal`, no value |
| C11 | R6 | negative | part missing on the board | warning names net and pad, net ideal, exit 0 |
| C12 | R6 | positive | matching board | no warning |
| C13 | edge | negative | unknown net in the config | exit 1, E1550 with the net |

## Required tests

- new test file of this ticket in `crates/lohuwika-cli/tests/`, all tests of `lohuwika-layout`

## Done when

- All checks and required tests pass.
