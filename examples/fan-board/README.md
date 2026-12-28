# Fan board: devices on connectors

A small controller board drawn in KiCad (`fan-board.kicad_sch`): fuse `F1`, input capacitor
`C1`, tach pull-up `R1`, and three connectors. The project file `fan-board.lohuwika.toml` puts
library parts on the connectors, without touching the KiCad files (LoHuWiKa#335,
[docs/api/project.md](../../docs/api/project.md)):

| Connector | Pins | Device | Part |
|---|---|---|---|
| `J1` | 1 `/VBAT`, 2 `GND` | `battery` | `generic_battery_li_lfp`, 4 cells, 90 % charged |
| `J2` | 1 `GND`, 2 `/V12`, 3 `/TACH`, 4 `/PWM` | `fan` | `generic_fan_4pin` |
| `J3` | 1 `/V12`, 2 `GND` | `strip` | `generic_led_strip`, 2 m, dimmed to 50 % at 1.5 s |

`board.cir` is the netlist of the board (the fuse as its cold resistance, 20 mΩ; the PWM line
held at 5 V, full speed). `fan-board.net` is the KiCad netlist export of the schematic
(`kicad-cli sch export netlist --format kicadsexpr fan-board.kicad_sch`); it maps `J2.2` to the
net `/V12`, which is the node `v12` of `board.cir`.

```sh
lohuwika check-project examples/fan-board/fan-board.lohuwika.toml --library library
lohuwika test examples/fan-board/fan-board.lohuwika.toml --library library
lohuwika run examples/fan-board/fan-board.lohuwika.toml --library library -o fan.csv
```

| Test entry | Limit | Simulated |
|---|---|---|
| `fan.speed` at 2 s | at least 1500 rpm | 2117 rpm |
| `v(v12)` from 0 s to 2 s | 11 V to 14.6 V | 12.6 V to 12.8 V |
| `limit_violations` | 0 | 0 |

`check-project` ends with `check-project: ok`, `test` with `1 passed, 0 failed, 0 errors`.
Run time: under 1 s each. The test `c24_the_example_checks_runs_and_passes_without_touching_kicad`
(`crates/lohuwika-cli/tests/project_sidecar.rs`) runs all three and compares the bytes of the
`.kicad_*` files before and after.
