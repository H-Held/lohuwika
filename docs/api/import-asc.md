# Import of LTspice schematics (`.asc`)

`lohuwika import asc` turns an LTspice schematic into a netlist for `lohuwika run`, without
redrawing. Ticket: LoHuWiKa#072.

```text
lohuwika import asc rc.asc -o rc.cir
lohuwika run rc.cir -o rc.csv
```

| Option | Meaning |
|---|---|
| `-o`, `--output <file>` | netlist file; without it the netlist goes to standard output. An existing file is overwritten |
| `--symbols <dir>` | further folder with `.asy` files, may be given more than once |

Exit codes: 0 imported (also with warnings), 1 error, no file written, 2 invalid command line, also when
`-o` is the schematic or a file the netlist includes ([rule](transient.md#files-that-are-never-replaced)).

After the import the program checks whether `lohuwika run` takes the netlist. If not:
`warning: lohuwika run does not take the netlist yet: <first reason>`. The file is written, so you can
complete it. The usual reason is a missing `.model`: LTspice has its own model library, LoHuWiKa
must not contain it. Put the model into the schematic or the netlist.

## Symbols

Built in, with all eight orientations: `res`, `cap`, `ind`, `voltage`, `current`, `diode`, `zener`,
`schottky`, `led`, `npn`, `pnp`, `nmos`, `pmos`, `bv`, `bi`, `e`, `g`, `f`, `h`, `sw`. `lohuwika run`
does not simulate `F` and `H` yet.

Other symbols: `<name>.asy` next to the schematic, then in the folders of `--symbols`. Upper and lower case
do not matter. A name with a folder (`Opamps\LT1001`) is also found without the folder. A file wins over
the built-in table, as in LTspice. No LTspice file is part of LoHuWiKa. Copy the ones you need from your
installation.

## Nets

- Wires join where one ends on the other or on a pin. Two that only cross do not.
- Net names come from the labels. Ground is `0`, also for the label `GND`. The same label at two places is
  one net; upper and lower case are the same.
- Nets without a label: `N001`, `N002`, ... These numbers differ from LTspice. Label the nets you measure.
- Open pin: own net `NC001` and `warning: pin R1.2 at (96, 80) unconnected`.
- Two labels on one net: one name stays, with a warning. A space or one of `,()={}'";$` in a label
  becomes `_`, with a warning.

## What changes in values

| LTspice | Netlist |
|---|---|
| `1µ` | `1u` |
| `4K7`, `4R7` | `4.7K`, `4.7` |
| `SINE(...)` | `SIN(...)` |
| `AC 1` without a DC value | `0 AC 1` |
| `PULSE(...)` with an edge of 0 s | edge of a tenth of the shorter level (assumed), with a warning. LoHuWiKa would take the print step |
| `Rser`, `Lser`, `Rpar`, `Cpar` of `C`, `L`, `V` | own elements `Rser_C1`, ... |
| rating, maker and part number of `R`, `C`, `L` | dropped |
| MOSFET with three pins | bulk joined with source |
| no model name | `D`, `NPN`, `PNP`, `NMOS`, `PMOS` with default values (`.model D D`) |
| instance name without the element letter (`U1`) | with the letter (`XU1`) |

LTspice gives an inductor 1 mOhm in series when nothing is given. The netlist does not.

## Directives

`TEXT` lines with `!` are copied. Changed forms:

| LTspice | Netlist |
|---|---|
| `.tran 10m`, `.tran 0 10m` | `.tran 1e-05 10m`: print step = time shown / 1000 |
| `.meas x AVG V(a) FROM 1m TO 2m` | `.meas tran x AVG V(a) FROM=1m TO=2m` |
| `trig v(a)=1 rise=1` | `trig v(a) val=1 rise=1` |
| `avg V(a)*I(R1)` | `avg {V(a)*I(R1)}` |
| `.param a 5` | `.param a=5` |
| `.lib file` | `.include "file"`; the path counts from the folder of the netlist |

A line LoHuWiKa does not run stays as `* not supported by lohuwika: <line>` and is a warning: for example
`.four`, `.ac`, `.func`, `K` elements, `.step temp`, `startup` in `.tran`, plot options. Syntax of measurements:
[measurements.md](measurements.md).

## Files

Encodings: UTF-8, UTF-16LE, else Windows-1252. Not supported: hierarchical sheets, writing `.asc`.

## Errors

| Code | Text |
|---|---|
| E1100 | `symbol '<name>' at (<x>, <y>): no pin data; put <name>.asy next to the file or use --symbols` |
| E1101 | `<file>: unknown text encoding` |
| E1102 | `<file>: not an LTspice schematic` or `symbol`: no `Version` line at the start |
| E1103 | `<file> line <n>: unknown orientation '<o>'` |
| E1104 | `<file>: cannot read: <reason>` or `cannot write` |
| E1105 | `<file>: symbol '<name>' at (<x>, <y>): hierarchical sheets are not supported`: symbol without `Prefix` |
| E1106 | `<file> line <n>: invalid <keyword> line` |

Pin positions and orientations were compared with two public symbol sets and 355 public schematics; none
of these files is in the repository.
