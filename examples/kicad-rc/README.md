# RC low-pass from a KiCad project

A small KiCad 10 project (own work): pulse source V1, R1 = 1 kΩ, C1 = 1 µF, τ = 1 ms. The import
turns it into a netlist without KiCad (LoHuWiKa#242, [docs](../../docs/api/import-kicad.md)).

```sh
lohuwika import kicad examples/kicad-rc/rc.kicad_pro -o rc.cir
lohuwika run rc.cir -o rc.csv
```

| File | Content |
|---|---|
| `rc.kicad_pro`, `rc.kicad_sch` | the project. V1 has the fields `Sim.Device` = `V`, `Sim.Type` = `PULSE`, `Sim.Params`; R1 and C1 get their model from `Value`. A text item holds `.tran`, `.meas` and `.check` |
| `rc.kicad_pcb` | board with R1 and C1 (V1 is not on the board). It matches the schematic: no `W1490` |
| `circuit.cir` | the same circuit written by hand, with the KiCad net names `/in` and `/out` |

Both netlists give the same node voltages. Pulse 0 V to 5 V for 2.5 ms, then 0 V:

| Measurement | Expected | Simulated | `.check` |
|---|---|---|---|
| `vout_half`: `v(/out)` at 2.5 ms | 5 · (1 − e^−2.5) = 4.5896 V | 4.58938 V | 4.58 V to 4.60 V |
| `vout_end`: `v(/out)` at 5 ms | 4.5896 · e^−2.5 = 0.3767 V | 0.377327 V | 0.37 V to 0.38 V |

Run time: well under 1 s.
