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
| `4K7`, `4R7` as a number, also in `TEXT` lines, parameters of `X` and `.model` | `4.7K`, `4.7` |
| `SINE(...)` | `SIN(...)` |
| `AC 1` without a DC value | `0 AC 1` |
| `PULSE(...)` with an edge of 0 s | edge of a tenth of the shorter level (assumed), with a warning. LoHuWiKa would take the print step |
| `Rser`, `Lser`, `Rpar`, `Cpar` of `C`, `L`, `V` | own elements `Rser_C1`, ... |
| rating, maker and part number of `R`, `C`, `L` | dropped |
| MOSFET with three pins | bulk joined with source |
| no model name | `D`, `NPN`, `PNP`, `NMOS`, `PMOS`. Default values (`.model D D`) only when neither the sheet nor an [included file](#included-files) defines the model |
| instance name without the element letter (`U1`) | with the letter (`XU1`) |

LTspice gives an inductor 1 mOhm in series when nothing is given. The netlist does not.

Names never change, also when they look like a number: nets and devices in `V(3p3)` and `I(...)`, nets of
`TEXT` elements, models and subcircuits (`2N2222`), text in quotes. `POLY(...)` lines of `E` and `G` are
copied, `lohuwika run` does not take them.

In `E` and `G` lines a net may be called like a keyword (`vol`, `cur`, `value`, `table`, `freq`, `laplace`,
`poly`): `E1 a 0 vol 0 4k7` has the net `vol`, because a second net and a value follow. `lohuwika run`
takes such a word for the keyword: rename the net there. Names that only start with one (`vol_p`) work.

## Directives

`TEXT` lines with `!` are copied, without the comment after `;`. Changed forms:

| LTspice | Netlist |
|---|---|
| `.tran 10m`, `.tran 0 10m` | `.tran 1e-05 10m`: print step = time shown / 1000 |
| `.meas x AVG V(a) FROM 1m TO 2m` | `.meas tran x AVG V(a) FROM=1m TO=2m` |
| `trig v(a)=1 rise=1` | `trig v(a) val=1 rise=1` |
| `avg V(a)*I(R1)` | `avg {V(a)*I(R1)}` |
| `.param a 5` | `.param a=5` |
| `.lib file` | `.include "file"`; the path counts from the folder of the netlist |

`.ac dec|oct|lin` stays, also `.meas ac` with the functions and signals of
[`.meas ac`](ac-analysis.md#meas-ac) when the sheet has such a line. `lohuwika run` takes only one of `.tran`, `.dc`,
`.ac`, `.noise`, `.pz` and `.hb`: leave one active in the schematic. `mag(...)`, `db(...)` and `ph(...)` of LTspice are not
translated: write `mag_db(...)` and `phase_deg(...)`.

`.noise V(...) <source> dec|oct|lin` stays: [noise-analysis.md](noise-analysis.md), also `.pz` in the form of
[pole-zero.md](pole-zero.md#line) and `.hb <f0> <harmonics>` ([hb.md](hb.md#line)). `lohuwika run` has no `.meas` for them, so in a sheet with only such an analysis
every `.meas` line becomes a comment. `.check`, `.fft`, `.loop`, `.probe`, `.stim` and `.tol` stay as they are:
they are lines of LoHuWiKa.

`.dc` with start, stop and increment stays ([dc-sweep.md](dc-sweep.md)).

`K` lines with two inductors and a factor between -1 and 1, and `F` lines with a voltage source and a gain, stay:
[coupled-and-current-controlled.md](coupled-and-current-controlled.md). `K1 L1 L2 1`, the ideal transformer of LTspice,
becomes a comment, so **the windings are not coupled**: write 0.9999 in the schematic. For three windings write one line per
pair.

`.temp` with one number or one `{expression}` stays: [temperature](temperature.md).

`.board` lines and `coil=` of an inductor ([PCB coils](pcb-coils.md)) stay.

A line LoHuWiKa does not run stays as `* not supported by lohuwika: <line>` and is a warning: for example
`.four`, `.ac list`, `.noise ... list`, `.dc ... list`, `.temp` with a list of temperatures, `.tf`, `.func`, `K` lines with a factor of 1
or with three inductors, `.step temp`, `startup` in `.tran`, plot options. Syntax of measurements:
[measurements.md](measurements.md).

## Included files

The import reads the files of `.include`, `.inc`, `.lib` and of the symbols to see which models they define.
Paths count from the folder of the schematic, in an included file from its own folder. Of
`.lib <file> <section>` only the section counts. A model inside of a `.subckt` counts only there.

- A file that cannot be read: `warning: included file <file>: cannot read: <reason>`. The import goes on.
  Default models stand before the includes: when the file is there later, its model applies.
- `.lib <file>` inside an included file is an include for LTspice. `lohuwika run` takes it as the start of a
  section. The import adds no default model for what the file defines, so the run names the missing model. Change
  the line to `.include <file>`.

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
