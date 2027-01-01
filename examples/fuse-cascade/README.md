# Fuse cascade

A current enters a board at a screw and leaves it through a row of blade fuses of 25 A. The board heats up, the
current spreads over the fuses by the resistance of copper and fuses, and an overloaded row blows one after the
other (LoHuWiKa#039). Works on Windows and Linux, no KiCad needed.

```sh
lohuwika layout scenario examples/fuse-cascade/edge.toml
```

The report is `examples/fuse-cascade/edge-report/report.md`: checks, table of the blown fuses, plots of the currents,
a temperature map at every blow. Format of the files: [docs/api/layout.md](../../docs/api/layout.md#scenario-fuses-in-parallel-lohuwika039).

| Scenario | Current | Screw | Result |
|---|---|---|---|
| `sym.toml` | 200 A into 10 fuses | centre | no fuse blows in 600 s; 20 A each within 1 %; board at most 68 °C |
| `edge.toml` | 300 A into 10 fuses | in line with fuse 1 | F1 blows first after 4.6 s, then F2 to F10 in order within 0.05 s |
| `n8.toml` | 300 A into 8 fuses (1.5 times the rating) | centre | all blow after 1.1 s, from the middle outwards |

A run takes half a minute to three minutes.

## How much to believe

**No fuse was measured.** The report lists every fuse value with its status:

| Value | Status |
|---|---|
| time to blow at 1.1, 1.35, 1.6, 2 and 3.5 times the rating | windows quoted in public datasheets (ISO 8820-3); the standard was not read |
| `r_cold`, `r_th`, `c_th` of the 25 A fuse | **assumed**: own fit into these windows |
| element made of zinc (melting point, tempco) | **assumed** |

The windows are wide: at 1.35 times the rating from 0.75 s to 600 s. The times above are one possible fuse inside of
them. What the scenario does show: how the current divides, and that the row fails as a cascade.

`edge` is close to the limit: F1 carries 30.3 A when it blows, and the fuse of this model holds about 30.5 A for ever in
air of 25 °C. Without the heat of the board (`ambient_from_board = false`, copper `tempco = 0`) no fuse blows in 600 s.

Also assumed: footprints and size of the board, contact of the screw 50 µOhm on a pad of 12 mm, still air
(10 W/(m²·K)), usual FR4, all heat of a fuse goes into its two pads. An arc, molten metal and fire are not in the model.

## Board

Written by a program, not by hand:

```sh
cargo run --release --locked -p lohuwika-layout --example make_fuse_board
```

70 µm copper on both layers. Copper from the screw to the fuses (110 mm high), a second area from the fuses to the
bus bar `J2` at 0 V. Fuses `F1` to `F10` every 20 mm. The screw sits about 100 mm away from the row: that is why a
centred screw gives equal currents. `edge.kicad_pcb` is the same board with the screw over `F1`, `n8.kicad_pcb` has 8 fuses.
