# 369: transformers with a coupling of exactly 1

- Ticket: 369
- Asked: 2026-12-31, dennisclaude1
- Status: open

## Question

LTspice schematics often have `K1 L1 L2 1` for an ideal transformer. `lohuwika run` refuses a factor of 1 (E1451). What should happen with such a line?

## Why it matters

`import asc` keeps the line as a comment with a warning. The netlist then runs without the coupling, so a transformer has no output
voltage. Details: [369](../../tickets/archive/369-import-asc-newer-lines/rd.md),
[coupled inductors](../../docs/api/coupled-and-current-controlled.md).

## Options

| Option | Consequences |
|---|---|
| A: stays as it is | The user changes the schematic to 0.9999. No result with a changed factor, but the import gives no working transformer |
| B: the import writes 0.9999 and warns | Works at once. The result has 0.01 % leakage that the schematic does not have |
| C: `run` takes a factor of 1 | As LTspice. Needs its own ticket: the inductance matrix is singular, the solvers must take that |

## Recommendation

B. The warning names the changed value, and C can follow later.

## Blocked

Nothing. 369 merges with A, as its requirement R2 says.

## Can continue

Everything.

## Answer
