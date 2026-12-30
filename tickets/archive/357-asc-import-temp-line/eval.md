# 357 - `import asc` keeps `.temp` as a line - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `import asc` of a sheet with `!.temp 50` | line `.temp 50` in the netlist, no warning |
| C2 | R1 | negative | `!.temp 4k7` and `!.temp {T}` | `.temp 4.7k`, `.temp {T}`: only the number changes |
| C3 | R2 | positive | `run` of the imported netlist with `.temp 85` and a resistor with `tc1` | result of the netlist without `.temp` and `--temp 85` |
| C4 | R2 | negative | the same sheet without `.temp` | result at 27 degC, different from C3 |
| C5 | R3 | negative | `!.temp`, `!.temp 0 25 85`, `!.temp hot` | comment and warning `not supported by lohuwika: <line>`, exit 0 |
| C6 | R3 | positive | the netlist of C5 | runs at 27 degC |

## Required tests

- The new tests of this ticket and the tests of `lohuwika-spice` and `lohuwika-cli` (`import_asc`).

## Done when

- All checks and required tests pass.
