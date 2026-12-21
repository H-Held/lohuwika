# 072 - Import LTspice schematics - Eval

## Setup

`cargo build --release --locked`. Test `.asc` files drawn for this ticket (own files, not from LTspice examples) in `crates/lohuwika-cli/tests/data/asc/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R5, R6 | positive | `import asc rc.asc -o rc.cir`, then `run rc.cir` | netlist has R1, C1, V1 on the right nets, run exit 0, τ ±1 % |
| C2 | R2 | positive | resistor in all 8 orientations | same netlist connectivity in all 8 files |
| C3 | R2 | positive | BJT amplifier with `npn` | pins C, B, E on the right nets |
| C4 | R3 | positive | custom symbol with `.asy` next to file | pins read, netlist correct |
| C5 | R3 | negative | same without `.asy` | exit 1, `error E1100: symbol '...' at (...): no pin data; ...`, no output file |
| C6 | R4 | positive | `.tran` and `.meas` in TEXT | copied as directives |
| C7 | R4 | negative | `.four` in TEXT | kept as `* not supported by lohuwika: .four ...` |
| C8 | - | negative | pin off-grid without wire | warning `pin R1.2 at (...) unconnected` |
| C9 | - | positive | file saved as UTF-16LE | imported like UTF-8 |
| C10 | R1 | negative | random text file | exit 1, `E1102` |
| C11 | R2 | negative | symbol with `R45` | exit 1, `error E1103: <file> line <n>: unknown orientation 'R45'` |
| C12 | R5 | negative | FLAG `0` | net named `0`, no other ground name |
| C13 | R6 | negative | `.asc` with `.four` | produced netlist still runs, exit 0 |
| C14 | R6 | positive | RC with capacitor value `1µ`, saved once as UTF-8 and once as Windows-1252 (byte 0xB5), import and run | both netlists have `1u`, run exit 0, same result |
| C15 | R6 | negative | non-UTF-8 file with byte 0x81 | exit 1, `error E1101: <file>: unknown text encoding`, no output file |

## Required tests

- `all`

## Done when

- All checks pass.
