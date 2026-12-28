# KiCad test projects (LoHuWiKa#242)

Own work for the tests in `../../import_kicad.rs`, licence of the repository. No KiCad
library and no file of another project is in them. The schematics were written by a small
own script and saved in the KiCad 10 format with `kicad-cli sch upgrade` (KiCad 10.0.9).

| Folder | Content |
|---|---|
| `hier` | C2: sheet `amp.kicad_sch` used twice, symbol with three units, bus `D[0..1]` through a sheet pin, rotated and mirrored symbols, no-connect mark, crossing wires |
| `names-parent`, `names-local` | Same as `hier` with other names: which label names a net across sheets |
| `wires` | Wires that end on another wire, crossings with and without junction, pin in the middle of a wire, labels on wires |
| `power-names` | Power symbols (global and local), global labels `GND` and `0`, names of nets without a label |
| `orientation` | `Device:R` in all rotations and mirrors |
| `models` | C4 to C7, C14: models from the project file, `Sim.*` fields and `Value`; IC without a model |

`<name>.nets`: reference list of the nets, made with
`kicad-cli sch export netlist` of KiCad 10.0.9: one line per net, the KiCad name, a tab, then
`reference.pin` of every pin. The test compares the nets of the reader with these lines.
