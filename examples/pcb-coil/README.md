# Coil in the copper of a board

A square spiral on the front of a KiCad board, 8 turns from 10 to 26 mm, track 0.5 mm. The way back runs over two
vias on the other side to the connector J1. A 5 V step over 47 Ω drives it.

The netlist has no value for the coil: `L1 a 0 coil=ant` takes inductance and resistance from the board.
`lohuwika-layout.toml` says that `ant` is the copper between J1.1 and J1.2. Format:
[docs/api/pcb-coils.md](../../docs/api/pcb-coils.md).

```sh
lohuwika layout coil examples/pcb-coil/coil.kicad_pcb
lohuwika run examples/pcb-coil/circuit.cir -o coil.csv
```

| Value | Expected | Tool |
|---|---|---|
| inductance | modified Wheeler formula, only the spiral: 1.52 µH | 1.51 µH |
| resistance at 25 °C | track length 588 mm: 0.575 Ω | 0.570 Ω |

| Measurement | Expected | Simulated | `.check` |
|---|---|---|---|
| `i_end`: final current | 5 V / (47 Ω + 0.570 Ω) = 105.1 mA | 105.108 mA | 104 mA to 106 mA |
| `rise`: 10 % to 90 % | L / R · ln 9 = 69.9 ns | 69.3 ns | 67 ns to 72 ns |

The levels of `rise` are fixed values near 10 % and 90 % (10.5 mA and 94.4 mA). Run time: under 1 s.

The values are those for direct current: no skin and proximity effect, no capacitance of the winding. The board
is written by `crates/lohuwika-layout/tests/fixtures/make_coil.py` and was not opened in KiCad.
