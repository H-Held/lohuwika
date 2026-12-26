# Import of KiCad projects (`.kicad_pro`, `.kicad_sch`)

`lohuwika import kicad` turns a KiCad 10 project into a netlist for `lohuwika run`, without a netlist
export by hand. KiCad need not be installed: LoHuWiKa has its own reader of the schematic files.
KiCad files are only read, never written. Ticket: LoHuWiKa#242, first step of INT-01.

```text
lohuwika import kicad rc.kicad_pro -o rc.cir
lohuwika run rc.cir -o rc.csv
```

Example: [examples/kicad-rc](../../examples/kicad-rc/README.md).

| Option | Meaning |
|---|---|
| `<file>` | the project `<name>.kicad_pro` (the root sheet is `<name>.kicad_sch` next to it) or the root sheet itself |
| `-o`, `--output <file>` | netlist file; without it the netlist goes to standard output. An existing file is overwritten |

Exit codes: 0 imported (also with warnings), 1 error, no file written, 2 invalid command line. Exit 2
also when `-o` ends with `.kicad_sch`, `.kicad_pro`, `.kicad_pcb`, `.kicad_prl`, `.kicad_sym`,
`.kicad_mod` or `.kicad_dru`, or names a file the import reads (sheet, project file, board, a file the
netlist includes); the file stays unchanged.

After the import the program checks whether `lohuwika run` takes the netlist. If not:
`warning: lohuwika run does not take the netlist yet: <first reason>`. The file is written. The usual
reasons: no `.tran`, a library part without `--library` at the run.

## What is read

- Symbols with units, rotation and mirror. The pins come from the symbols embedded in the schematic
  (`lib_symbols`), so no symbol library is needed.
- Wires, junctions, buses (`D[0..7]`, `{SDA SCL}`, `I2C{SDA SCL}`), no-connect marks.
- Local, global and hierarchical labels, global and local power symbols, hidden power input pins.
- Sheets, also a sheet used several times. A sheet file is looked for next to the sheet that uses it,
  then next to the root sheet.
- Text items that start with `.` are simulation directives (`.tran`, `.meas`, `.check`, ...). Every line
  is copied, except `.end`. `.control` ... `.endc` blocks are left out with a warning. A text item of a
  sheet used twice is copied once.

Files of KiCad 6 to 9 are read too, but only KiCad 10 files are tested. A file version newer than
KiCad 10.0 is an error (E1494).

## Nets

Connections and names as KiCad 10 makes them. The test projects compare the nets with
`kicad-cli sch export netlist` of KiCad 10.0.9.

- Wires join at their ends. A pin joins a wire only at the wire end, a label or junction anywhere on
  it. Two wires that only cross do not join. A wire that ends on the middle of another one joins it
  only with a junction.
- Same text, same net: global labels and global power symbols everywhere; local labels and local power
  symbols on one sheet. A hierarchical label joins the sheet pin of the same name.
- Bus: through a sheet pin the k-th member of the bus in the sheet joins the k-th member of the bus
  outside. A bus member is a local name on its sheet: the wire label `D0` joins member `D0`.
- Name: the strongest name on the net wins, in this order: global label, global power symbol, local
  power symbol, local label, hierarchical label, sheet pin, pin. Then the name of the higher sheet,
  then the smaller name.
- Local names start with the sheet path: `/out` on the root sheet, `/ch1/out` in sheet `ch1`.
- A net without a label is named after a pin: `Net-(R1-Pad1)`, `Net-(D1-K)` (pin name), `Net-(U1B--)`
  (unit B). A single pin or a net with a no-connect mark: `unconnected-(R1-Pad2)`.

In the netlist:

| KiCad net | Netlist node |
|---|---|
| `0`, `GND` in any case (`gnd`, `Gnd`) | `0`, because `lohuwika run` takes `gnd` as ground |
| a space or one of `,()={}'";$` | `_`: `Net-(R1-Pad1)` becomes `Net-_R1-Pad1_` |
| two names that become equal (upper and lower case are the same) | the second gets `_2`, with a warning that names both |

When a project has more than one of them, all are node 0 and a warning names them:
`warning: nets 'GND' and '0' both become node 0`. KiCad keeps them apart.

A `/` stays in the node name: `v(/out)` is the column of `lohuwika run`. In a `{...}` expression a `/` is
a division; there use `.meas` with `v(/out)` or rename the label.

## Model of a symbol

First match wins:

1. Entry in the project file `<project>.lohuwika.toml` (the file of [`lohuwika test`](test.md)), table
   `[kicad.parts]`.
2. The fields `Sim.Device`, `Sim.Type`, `Sim.Params`, `Sim.Library`, `Sim.Name`, `Sim.Pins`.
3. R, C and L from the field `Value`: reference `R...`, `C...` or `L...` with two pins and a number
   as value (`4k7`, `100nF`, `1M` = 1 MΩ, `2.2 kΩ`).

Library parts come only from the project file; the `Sim.*` fields describe SPICE elements and
models, as in KiCad (decided in LoHuWiKa#242, before an open question of INT-01).

Left out: power symbols, references that start with `#`, symbols without pins, symbols with "exclude
from simulation" or the field `Sim.Enable` = `0`. Their pins still join nets.

A symbol without a model is an error that lists all of them: `error E1491: 2 symbols without a model:
U1 (LM358), Q1 (BC547)`. No netlist is written.

### Project file

```toml
netlist = "rc.cir"

[kicad.parts]
R1 = "generic_resistor"
U1 = { part = "generic_opamp", pins = ["3", "2", "1", "8", "4"], gbw = "1Meg" }
```

- A string: the [library part](library.md); the netlist line is `XR1 <nodes> generic_resistor`.
- A table: `part`, optional `pins`, the other keys are parameters of the part (`gbw=1Meg`).
- Nodes: in the order of the symbol pin numbers (`1`, `2`, `10`, `A1`), or in the order of `pins`
  (symbol pin numbers in the order of the part pins). A pin not in `pins` is not connected to the part.
- `lohuwika run --library <dir>` needs the library of the parts.
- A reference that is not in the schematic: `error E1493: [kicad.parts]: no symbol 'R99' in the
  schematic`.

### `Sim.*` fields

| `Sim.Device` | `Sim.Type` | `Sim.Params` | Netlist |
|---|---|---|---|
| `R`, `C`, `L` | none or `=` | `r=`, `c=`, `l=`; without it `Value` | `R1 a b 1k` |
| `V`, `I` | `DC` (default) | `dc=`, `ac=` | `V1 a b DC 5 AC 1` |
| `V`, `I` | `SIN` | `dc= ampl= f= td= theta= phase= ac=` | `SIN(0 1 1k)` |
| `V`, `I` | `PULSE` | `y1= y2= td= tr= tf= tw= per= ac=` | `PULSE(0 5 0 1u)` |
| `V`, `I` | `PWL` | `pwl="0 0 1m 5"` | `PWL(0 0 1m 5)` |
| `D` | none | model parameters | `D1 a k __D1` and `.model __D1 D(is=...)` |
| `NPN`, `PNP` | none or `GUMMELPOON` | model parameters | `Q1 c b e __Q1` |
| `NMOS`, `PMOS` | none or `MOS1` | model parameters | `M1 d g s b __M1`; 3 pins: bulk = source |
| `E`, `G` | none | `gain=` | `E1 o+ o- c+ c- 10` |
| `SUBCKT` | none | parameters | `X1 <nodes> <Sim.Name> <params>` |

- Without `Sim.Device`: `SUBCKT` when `Sim.Library` is given, else the letter of the reference
  (`R`, `C`, `L`, `V`, `I`, `D`).
- `Sim.Library` and `Sim.Name`: the model `Sim.Name` of the file `Sim.Library` (relative to the
  project). The netlist gets `.include "<file>"`, relative to the folder of `-o`. With `Sim.Library` a
  `D`, `NPN`, ... uses the model of the file instead of `__<ref>`.
- `Sim.Pins`: `<symbol pin>=<model pin> ...`. Model pins by number (1, 2, ...) or by name: `+ -` for
  R, C, L, V, I; `A K` for D; `C B E` for NPN, PNP; `D G S B` for NMOS, PMOS; `+ - C+ C-` for E, G; the
  ports of `.subckt <Sim.Name>` in `Sim.Library`. Without `Sim.Pins`: symbol pins in number order.
- Other devices and types (`SPICE`, `TLINE`, `EXP`, ...) are not supported: E1497.

## Board

When `<project>.kicad_pcb` exists, its pads are compared with the pins of the symbols on the board
("exclude from board" is not set). One warning per reference, the netlist is still written:

```text
warning W1490: R1: schematic and board differ: pad 2 is on net '/x' in the board, on '/in' in the schematic
warning W1490: C9: schematic and board differ: footprint not in the schematic
```

Also: `no footprint in the board`, `pin 3 has no pad`, `pad 5 has no pin`. A pad without a net and a
single pin (`unconnected-(...)`) are the same. A board that cannot be read gives
`warning: board not compared: <reason>`.

## Errors

| Code | Text |
|---|---|
| E1490 | `<file>: not a KiCad schematic (<reason>)`, also for a damaged or cut file |
| E1491 | `<n> symbols without a model: <ref> (<value>), ...` |
| E1492 | `sheet file '<file>' of sheet '<name>' not found` |
| E1493 | `[kicad.parts]: no symbol '<ref>' in the schematic` |
| E1494 | `<file>: file version <v> is newer than supported (20260306)` |
| E1495 | `sheet '<name>' contains itself`; also more than 10000 sheet instances |
| E1496 | `<project file>:<line>: <problem>`: invalid TOML or an entry of `[kicad.parts]` of the wrong form |
| E1497 | `<ref>: <problem>`: `Sim.*` fields or `pins` that cannot be used |
| E1498 | `<file>: cannot read: <reason>`, `<file>: cannot write: <reason>` |
| W1490 | `<ref>: schematic and board differ: <what>` |

All errors exit with 1 and write no file.

## Not covered

Several boards (INT-02), parasitics from the board (INT-03), off-board devices (INT-09), live data from
KiCad (LoHuWiKa#021), writing KiCad files, KiCad 5 and older (`.sch`). Text variables (`${...}`) in
labels are not replaced.

Related: [import of LTspice schematics](import-asc.md).
