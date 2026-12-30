# Coils in the copper of a board: `.board` and `coil=`

A coil made of tracks or zones is an inductor of the netlist. The values come from the KiCad board: no
copying by hand, and a changed board changes the simulation. Ticket: LoHuWiKa#178. How the values are
computed, and what the model leaves out: [layout.md](layout.md#tool-coil-inductance-of-copper-lohuwika178).

```spice
* A coil on the board at a step
V1 in 0 PULSE(0 1 0 1n 1n 1 2)
R1 in a 10
L1 a 0 coil=ant
.board "antenna.kicad_pcb"
.tran 1n 2u
.end
```

`lohuwika-layout.toml` next to the board says which copper is the coil:

```toml
[[coil]]
name = "ant"
from = "J1.1"
to = "J1.2"
```

A complete example: [examples/pcb-coil](../../examples/pcb-coil/README.md).

## Lines

`.board "<file.kicad_pcb>" [config="<file>"]`

- **Paths** count from the folder of the file with the `.board` line. In an included file that is the folder of
  the included file, as for `.include`.
- Without `config=`: `lohuwika-layout.toml` next to the board, as for `lohuwika layout`.
- One `.board` line per netlist, not inside of a `.subckt`. It applies to all coils, also in subcircuits and
  library files.
- Board and config are always read and checked, also when no element uses a coil.
- `{...}` in the file name is not replaced.

`L<name> <n1> <n2> [<value>] coil=<name>`

- The element is the inductance in series with the DC resistance of the copper. `n1` is the end `from`.
  `i(L1)` is the current. The node between both parts is `v(l1#coil)` in the results.
- Upper and lower case of the coil name are the same.
- **With a value** (`L1 a b 4.7u coil=ant`) the value is the inductance. The resistance still comes from the
  board. A notice says it once: `notice: L1: typed inductance used instead of coil 'ant' (<n> nH)`.
- Only coils that an element names are computed.
- Other words of an inductor stay as they are.

## Where it works

Every command that reads a netlist:

| Command | Note |
|---|---|
| `run` with `.tran`, `.op`, `.dc`, `.ac`, `.noise`, `.pz`, `.loop`, `.step`, `--shoot`, `--cosim` | |
| `run --mc`, `--wc` | the inductance has the tolerance of `L` elements, the resistance of the copper stays |
| `run --cache`, `--reuse` | a changed board or config is a miss, also when the coil stays the same |
| `test`, `robust`, `fit`, `report` | drift faults of `robust` change the inductance only. `open` and `short` replace inductance and resistance |
| `import asc` | the lines stay. The check after the import reads the board next to the netlist |
| `run`, `test` and `check-project` with a [project file](project.md) | also with its `[[sweep]]` and `[[tolerance]]` |
| `import kicad` | a `.board` line as a text item of the schematic stays, as with `import asc` |

A program that uses the crate `lohuwika-spice` gives the values itself (`lohuwika_spice::board::resolve`).
Without that a `.board` line is an error (E1488), not ignored.

The warnings of the layout tool, for example about copper of another net under the coil, are warnings of the
run at the `.board` line.

## Errors

All with file and line, exit code 1.

| Code | Text |
|---|---|
| E1482 | `<element>: coil=<name> needs a .board line` |
| E1483 | `<element>: no coil '<name>' in <config>` |
| E1488 | `.board: this command does not read boards`: only in programs that use the library |
| E1489 | `.board: expected "<file.kicad_pcb>" [config="<file>"]`, `.board: only one .board line is supported`, `.board: not inside a .subckt; one line for the whole netlist`, `<element>: coil= needs the name of a coil` |

Errors of the board, its config and the copper come at the `.board` line with the codes of
[layout.md](layout.md#exit-codes-and-errors), for example E0700 for a missing board and E1480 for a gap in
the copper.
