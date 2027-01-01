# Copper of a board in the simulation: `.board`, `coil=` and `parasitics=`

A coil made of tracks or zones is an inductor of the netlist. The values come from the KiCad board: no
copying by hand, and a changed board changes the simulation. Ticket: LoHuWiKa#178. The resistance and
inductance of the traces between the parts: [below](#traces-parasitics); coils that see each other: [below](#coupling-of-the-coils-coupling). How the values are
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

`.board "<file.kicad_pcb>" [config="<file>"] [parasitics=off|selected|full] [coupling=off|on]`

- **Paths** count from the folder of the file with the `.board` line. In an included file that is the folder of
  the included file, as for `.include`.
- Without `config=`: `lohuwika-layout.toml` next to the board, as for `lohuwika layout`.
- One `.board` line per netlist, not inside of a `.subckt`. It applies to all coils, also in subcircuits and
  library files.
- Board and config are always read and checked, also when no element uses a coil.
- `{...}` in the file name is not replaced.
- `config=`, `parasitics=` and `coupling=` in any order.

`L<name> <n1> <n2> [<value>] coil=<name>`

- The element is the inductance in series with the DC resistance of the copper. `n1` is the end `from`.
  `i(L1)` is the current. The node between both parts is `v(l1#coil)` in the results.
- Upper and lower case of the coil name are the same.
- **With a value** (`L1 a b 4.7u coil=ant`) the value is the inductance. The resistance still comes from the
  board. A notice says it once: `notice: L1: typed inductance used instead of coil 'ant' (<n> nH)`.
- Only coils that an element names are computed.
- Other words of an inductor stay as they are.

## Traces: `parasitics=`

A trace between two parts is ideal by default. With `parasitics=` it is a resistance in series with an
inductance (LoHuWiKa#360). So the voltage drops and overshoots of the copper are in the simulation.

| Word | Nets |
|---|---|
| `parasitics=off` | none, the default. Results and output are the same bytes as without the word |
| `parasitics=selected` | the nets of `[parasitics] nets` in the config |
| `parasitics=full` | all nets that are in the netlist and on the board |

```toml
[parasitics]
nets = ["OUT", "/SW"]   # as on the board
```

```spice
* A load step 40 mm away from the supply
XJ1 out 0 supply
XU2 out 0 load
.board "power.kicad_pcb" parasitics=full
```

- **Each part is at its own pad.** The copper of a net is a tree between the parts. All pads of a part on one net are one
  point, joined in the part. A chain of tracks without a branch is one resistance and one inductance.
- **Nodes:** `v(out)` is the net at the first part in the netlist. The others are `v(out#u2)`. Junctions are `v(out#1)`,
  `v(out#2)`. The branches are the inductors `i(lout#1)`, `i(lout#2)`. `.ic v(out)=5` counts for all of them.
- **An element is the part with the same name**, or with the name behind its first letter: `XU2` and `MU2` are `U2`. A pad
  belongs to a pin through the name of the net, not through its number. Upper and lower case are the same.
- **A net** is found by its name as `import kicad` writes it. A `/` in front can be missing in the netlist. `0` and `GND` are
  the same.
- **Sources need a part too.** A supply `V1` that is no part of the board makes its net ideal. Put it into a subcircuit with
  the name of the connector, as `XJ1` above.
- Only nets outside of subcircuits. Control inputs of E, G and S, formulas and a co-simulation use `v(out)`.
- Traces have no tolerance (`--mc`, `--wc`) and no faults in `robust`.

**The table** comes before the run as a notice. Every net is in it once, with values or the reason why it is ideal:

```text
power.cir:4: notice: parasitics: resistance and inductance of the copper from pad to pad, direct current, 25 degC
  net  pads                copper
  out  J1.1, U2.1, U3.1    J1.1 to U2.1 37.80 mOhm 38.18 nH; J1.1 to U3.1 37.66 mOhm 38.09 nH
  0    J1.2, U2.2, U3.2    zone, ideal
```

| Reason | Warning |
|---|---|
| `zone, ideal`: the net has a copper zone | |
| `not selected`, `not on the board`, `not in the netlist`, `only one part on it`, `copper of the coil '<name>'` | |
| `pad <part>.<pin> is not on the board`, `pad <part>.<pin> is not on this net of the board` | yes |
| `no copper from pad <a> to pad <b>`, `<pad> lies under another pad`, `its pads touch each other` | yes |
| `grid_mm <h> closes a gap of ...` | yes |

Parts whose pads touch or overlap are one node. With further parts on the net the table says `<pad b> touches <pad a>` (LoHuWiKa#408).

The warning is `parasitics: net '<net>' stays ideal: <reason>`. The run goes on. Parts of the board that the netlist does not
have give no warning.

**How it is computed:** the solver of the tool `dc` gives the current from pad to pad on the grid of `[dc]`, the inductance
is the partial inductance as for a [coil](layout.md#tool-coil-inductance-of-copper-lohuwika178). Pads and the lands of vias are ideal conductors, so
a trace begins at the edge of its pad. The resistance counts the drawn width of a track, also when the grid does not fit it.

**Limits:**

- Direct current: no skin effect. No magnetic coupling (`coupling=` is only for coils): neither between nets nor between the branches of
  one net. Capacitance only with [`capacitance`](#capacitance-of-the-traces). The return path is not part of a partial inductance.
- A zone of another net over or under a trace lowers the real inductance. One warning names these nets.
- A net with a loop is not a tree. The tree is an approximation; the table says `loop in the copper` with the
  largest error of a resistance when it is above 2 %.
- The limits of a coil apply to each net: 150 000 copper cells and 30 million cells times parts (E1484), 4 million grid
  cells (E0901). A net with 8 parts and about 38 000 cells takes 0.1 s and 180 MB, once per call.

### Capacitance of the traces

`[parasitics] capacitance` in the config adds capacitors to the traces of `parasitics=selected|full` (LoHuWiKa#361):

| Value | Capacitors |
|---|---|
| `"off"` | none, the default. Results and output are the same bytes as without the key |
| `"plane"` | from every branch to the nearest zone of another net over it and under it |
| `"full"` | also between parallel traces of different nets on the same and on the neighbouring layers |

```text
  capacitance to planes and to parallel traces, from the cross-sections of the traces
  a to 0: 3.216 pF
  a to b: 0.4339 pF
  a: no plane over or under 5.00 of 20.00 mm: F.Cu (15.00, 20.00) to (20.00, 20.00)
  3 pairs below 1 fF left out
```

- **Stack-up:** thickness and `epsilon_r` of every dielectric between the copper layers come from `(stackup ...)` of the board (KiCad: Board
  Setup, Physical Stackup). A missing value is E1551. Copper without a thickness counts as 0.035 mm; a
  thickness of 0 is E1551.
- **How it is computed:** each track is cut into pieces of 0.1 mm. The electrostatic field in the cross-section of a piece gives its
  capacitance per length. The sum of a branch is half at each end, that of two branches a quarter between every two ends.
  Copper without current, a pad or a trace that ends nowhere, belongs to the node it hangs on. Tracks that lie on each other count once.
- **Accuracy:** within 5 % of the closed formulas for microstrip (Hammerstad and Jensen) and stripline (Cohn), within 10 % of an
  independent field solution for two parallel traces.
- **A plane** is a zone, or several zones of one net, that lies under or over the whole width of the trace. In the field it has no end. Parts of a trace without one have no
  capacitance to a plane; the table names them.
- **Nets:** a plane or trace whose net is not in the netlist, or is a coil, gets no capacitor. It is copper at 0 V in the field and shields
  what lies behind it. A warning names such planes.
- Traces count as parallel up to 30 degrees. On the own layer the nearest one on each side counts, on a neighbouring layer the
  nearest six. The gap is up to 10 times the distance to the plane, without a plane 10 times the height of the board. Next to a trace that is
  not parallel the gap goes in steps of 5 %.
- **Not included:** pads and vias, zones on the layer of the trace, the solder mask, traces that cross, two pieces of the same net,
  losses of the dielectric. One capacitor at each end of a branch is enough for traces much shorter than a wavelength.
- Time on 4 cores: 150 parallel traces of 100 mm over a plane need less than 1 s more than without capacitance, 18 traces on six layers without a
  plane 4 s.

## Coupling of the coils: `coupling=`

With `coupling=on` every two coils that the netlist uses have their mutual inductance (LoHuWiKa#362), for example the coils of an
antenna pair or two power loops next to each other. The default is `off`: same results and output as without the word.

```spice
* The voltage in an open coil below the driven one
I1 0 a PWL(0 0 1u 1)
L1 a 0 coil=top
L2 b 0 coil=bottom
R2 b 0 1meg
.board "pair.kicad_pcb" coupling=on
.tran 10n 1u
```

- **Sign:** `from` is the end with the dot. A current that grows from `from` to `to` in one coil gives a positive voltage from `from` to
  `to` in a coil that runs the same way. Swapped `from` and `to` of one coil change the sign.
- **Value:** the magnetic energy of both currents in the field of each other, with the bars and formulas of the inductance of
  [one coil](layout.md#tool-coil-inductance-of-copper-lohuwika178). Two square coils on two layers fit the closed formula within 1 %.
- It works as one [`K` line](coupled-and-current-controlled.md) per pair. A `K` line of the netlist for the same pair is E1454.
- **A typed inductance** (`L1 a b 4.7u coil=ant`) keeps the coupling factor, not the mutual inductance. The notice about the typed value says it.
- **Weak pairs** with a coupling factor below 1e-4 are left out if the rest is still physical.
- The same coil in two elements, or coils that share copper, end with E1552: such inductances do not exist.

**Limits:** only coils (`coil=`), not the traces of `parasitics=`. No eddy currents in planes and other copper, no skin and proximity effect, no
ferrite. The time grows with the number of pairs times the copper cells of both coils.

## Where it works

Every command that reads a netlist:

| Command | Note |
|---|---|
| `run` with `.tran`, `.op`, `.dc`, `.ac`, `.noise`, `.pz`, `.loop`, `.step`, `--shoot`, `--cosim` | |
| `run --mc`, `--wc` | the inductance has the tolerance of `L` elements, the resistance of the copper stays |
| `run --cache`, `--reuse` | a changed board or config is a miss, also when the coil stays the same |
| `test`, `robust`, `fit`, `report` | drift faults of `robust` change the inductance only. `open` and `short` replace inductance and resistance; a [coupled](#coupling-of-the-coils-coupling) coil stays in place, see [robust.md](robust.md) |
| `import asc` | the lines stay. The check after the import reads the board next to the netlist |
| `run`, `test` and `check-project` with a [project file](project.md) | also with its `[[sweep]]` and `[[tolerance]]` |
| `import kicad` | a `.board` line as a text item of the schematic stays, as with `import asc` |

A program that uses the crate `lohuwika-spice` gives the values itself (`lohuwika_spice::board::resolve`).
Without that a `.board` line is an error (E1488), not ignored. Traces come from `CoilSource::traces`, the coupling of
coils from `CoilSource::mutual`.

The warnings of the layout tool, for example about copper of another net under the coil, are warnings of the
run at the `.board` line.

## Errors

All with file and line, exit code 1.

| Code | Text |
|---|---|
| E1482 | `<element>: coil=<name> needs a .board line` |
| E1483 | `<element>: no coil '<name>' in <config>` |
| E1488 | `.board: this command does not read boards`, `.board: this command does not read traces`, `.board: this command does not read the coupling of coils`: only in programs that use the library |
| E1489 | `.board: expected "<file.kicad_pcb>" [config="<file>"] [parasitics=off\|selected\|full] [coupling=off\|on]`, `.board: coupling=<word>: expected coupling=off or coupling=on`, `.board: parasitics=<word>: expected parasitics=off, parasitics=selected or parasitics=full`, `.board: only one .board line is supported`, `.board: not inside a .subckt; one line for the whole netlist`, `<element>: coil= needs the name of a coil` |
| E1550 | `parasitics: net '<net>' is not on the board`: a net of `[parasitics] nets`, with `selected` and `full` |
| E1551 | `capacitance needs the stack-up of the board: <what> is missing`: with `[parasitics] capacitance`; `<what>` is `(stackup ...)`, `layer '<name>'`, or `thickness` or `epsilon_r` of a layer |
| E1552 | `coupling of the coils is not physical (smallest eigenvalue <x> H)`: with `coupling=on`, a coil in two elements or coils that share copper |

Errors of the board, its config and the copper come at the `.board` line with the codes of
[layout.md](layout.md#exit-codes-and-errors), for example E0700 for a missing board and E1480 for a gap in
the copper.
