# Layout analysis (`lohuwika layout`)

Analyses the saved KiCad 10 board file (`.kicad_pcb`). No KiCad needed at run
time, no KiCad code linked. Base of all layout tools; MCP wrapper later
(LoHuWiKa#042). Tickets: LoHuWiKa#032 (core, `info`), LoHuWiKa#036 (`dc`), LoHuWiKa#046
(`field`), LoHuWiKa#035 (`crossings`), LoHuWiKa#085 (`kelvin`), LoHuWiKa#033 (`loops`),
LoHuWiKa#034 (`decoupling`), LoHuWiKa#086 (`kelvin --dc`), LoHuWiKa#110 (`stray`), LoHuWiKa#049
(`hf`), LoHuWiKa#047 (`field --freq`), LoHuWiKa#080 (`peec`),
LoHuWiKa#037 (`thermal`), LoHuWiKa#178 (`coil`), LoHuWiKa#039 (`scenario`).

## Command line

```text
lohuwika layout <tool> <board.kicad_pcb> [--config <file>] [--group <name>]
              [--json] [--detail full|summary] [--save-baseline] [--compare]
              [--loss-out <file>] [--png <file>] [--png-dir <dir>] [--view <file>]
              [--ref-net <net>] [--ipc-check [--delta-t <K>] [--strict]] [--suggest]
              [--reference [--apply [--dry-run]]]
              [--nets <n1,n2,...>] [--sim <result.csv>] [--dc]
              [--assign <CAP:IC,...> [--save-config]] [--victims <n1,n2,...>]
              [--freq <list>] [--netlist <file>]
              [--t-end <s>] [--steady] [--csv <file>] [--png-every <s>]
              [--reduce <order> --ports <plus>:<minus>,... [--fmax <Hz>] -o <model.cir>]
lohuwika layout scenario <file.toml> [--out <dir>]
```

`scenario` reads a file of its own instead of a board: [below](#scenario-fuses-in-parallel-lohuwika039).

| Option | Meaning |
|---|---|
| `<tool>` | `info` (032), `dc` (036), `field` (046), `crossings` (035), `kelvin` (085), `loops` (033), `decoupling` (034), `stray` (110), `hf` (049), `thermal` (037), `coil` (178), `peec` (080) |
| `--config <file>` | config file. Default: `lohuwika-layout.toml` next to the board, if it exists |
| `--group <name>` | only the entries of this config group |
| `--json` | one JSON object (below) instead of text |
| `--detail full\|summary` | `full` (default): all values. `summary`: totals, trend, findings and the worst 10 entries of every list |
| `--save-baseline` | save the full answer as baseline (below) |
| `--compare` | compare with the saved baseline |
| `--loss-out <file>` | `dc` only: loss per grid cell (format below) |
| `--png <file>` | `dc` only: image of the current density |
| `--ipc-check` | `dc` only: compare every track width with IPC-2221 ([below](#track-width-check---ipc-check)) |
| `--delta-t <K>` | with `--ipc-check`: temperature rise, above 0, at most 100; default 10 |
| `--strict` | with `--ipc-check`: exit 3 when there are findings |
| `--png-dir <dir>` | `field`: one image per copper layer. `thermal`: folder for the images of `--png-every` |
| `--view <file>` | `field`: interactive HTML viewer. `thermal`: the same with the temperature and a time slider |
| `--ref-net <net>` | `field` only: net whose lowest voltage is 0 mV (wins over `[field] ref_net`) |
| `--suggest` | `kelvin`: print config entries for the current shunts of the board instead of the check. `loops`: list the pads of `--nets` per part |
| `--dc` | `kelvin` only: sense errors from the DC current distribution ([below](#sense-error---dc)) |
| `--nets <n1,n2,...>` | with `loops --suggest`: the nets |
| `--sim <file>` | `loops` and `stray`: CSV of `lohuwika run` with the currents of the loops or inductors |
| `--assign <CAP:IC,...>` | `decoupling` only: more entries for this run, for example `C5:U3,C6:U3`. An entry of the config for the same two parts wins. Not with `--group` |
| `--reference` | `decoupling` only: compare the capacitors with the reference layout in the library part of the IC ([below](#hot-loops-and-reference-layout-lohuwika101)) |
| `--apply` | with `--reference`: move the capacitors to the reference layout, in the KiCad that has the board open ([below](#apply-the-reference-layout---apply-lohuwika102)). Not with `--assign` |
| `--dry-run` | with `--apply`: only say what would move. Needs no KiCad |
| `--save-config` | with `--assign`: add these entries to the config file, or to a new `lohuwika-layout.toml` next to the board. A call that fails changes no file |
| `--victims <n1,n2,...>` | `stray` only: the nets to look at, instead of those of the config |
| `--freq <list>` | `hf`, needed: frequencies in Hz, a list `1e3,1e6` or `log:<from>:<to>:<per_decade>` ([below](#tool-hf-high-frequency-current-peec-lohuwika049)). `field`: adds return current, near field and EMC hotspots per frequency; also `default` ([below](#high-frequency---freq-lohuwika047)) |
| `--t-end <s>` | `thermal` only: calculate the temperature over this time |
| `--steady` | `thermal` only: calculate the final state; with `--t-end` after the run |
| `--csv <file>` | `thermal` only: one row per time step |
| `--png-every <s>` | `thermal` only, with `--t-end` and `--png-dir`: an image every so many seconds |
| `--netlist <file>` | `coil` only: write one subcircuit per coil ([below](#netlist-file---netlist)) |
| `--reduce <order>` | `peec` only, needed: number of current states of the reduced model, at least the number of ports, below the number of segments ([below](#tool-peec-reduced-model-of-the-board-network-prima-lohuwika080)) |
| `--ports <plus>:<minus>,...` | `peec` only, needed: the ports, each two terminals (pad `REF.PAD` or name of a `[[dc_source]]` or `[[dc_sink]]`) |
| `--fmax <Hz>` | `peec` only: upper frequency of the model, 1e-3 to 1e15; default 1e9 |
| `-o <model.cir>` | `peec` only, needed: file for the SPICE subcircuit |

With `--trace <dir>` (LoHuWiKa#045) the call is recorded as tool `layout <tool>`
with `detail` `full` or `summary`.

## Exit codes and errors

| Exit | When |
|---|---|
| 0 | run ok. Findings are not errors |
| 1 | input or config error (E0700 to E0703, E0705 to E0712, E0720, E0721, E0740 to E0743, E1320, E1321, E1325 to E1328, E1380, E1381), `dc` errors (E0900 to E0904), `coil` errors (E1480, E1481, E1484 to E1487), `field` errors (E0940 to E0944), `hf` errors (E0950 to E0952), `peec` errors (E1141 to E1145), `thermal` errors (E0901 to E0904, E0910 to E0912) |
| 2 | `--compare` without baseline (E0704), an option of another tool (E0706), `--delta-t` out of range (E0960), `--reduce` not below the network size (E1140), or invalid command line |
| 3 | findings with `--strict` |

Errors go to standard error, one line, exact text:

| Code | Text |
|---|---|
| E0700 | `error E0700: cannot read board '<path>': <reason>` |
| E0701 | `error E0701: '<path>' is not a KiCad 10 board (version <n>)`; `(version none)` without a version; `(line <n>: <problem>)` for a broken file |
| E0702 | `error E0702: unknown key '<key>' in <file>:<line>` |
| E0703 | `error E0703: unknown <kind> '<name>'`, kind `pad`, `net`, `ref`, `group`, `entry` |
| E0704 | `error E0704: no baseline at '<path>'; run with --save-baseline first` |
| E0705 | `error E0705: cannot read config '<path>': <reason>` or `error E0705: invalid config <file>:<line>: <problem>` (syntax, type, missing or duplicate name); `error E0705: cannot write config '<path>': <reason>` (`--save-config`) |
| E0706 | `error E0706: unknown layout tool '<tool>' (tools: info, dc, field, crossings, kelvin, loops, decoupling, stray, hf, thermal, coil, peec)`; exit 2: `error E0706: --loss-out and --png are options of the tool dc, not 'info'`, `error E0706: --loss-out is an option of the tool dc, not 'field'`, `error E0706: --view and --ref-net are options of the tool field, not '<tool>'`, `error E0706: --png is an option of the tool dc; field writes one image per layer with --png-dir <dir>`, `error E0706: --png-dir is an option of the tool field, not '<tool>'`, `error E0706: --ipc-check is an option of the tool dc, not '<tool>'`, `error E0706: --suggest is an option of the tools kelvin and loops, not '<tool>'`, `error E0706: --dc is an option of the tool kelvin, not '<tool>'`, `error E0706: --suggest does not work with --dc`, `error E0706: --sim and --nets are options of the tool loops, not '<tool>'`, `error E0706: --suggest needs --nets <n1,n2,...>`, `error E0706: --nets needs --suggest`, `error E0706: --assign and --save-config are options of the tool decoupling, not '<tool>'`, `error E0706: --save-config needs --assign <CAP:IC,...>`, `error E0706: --assign does not work with --group`, `error E0706: --victims is an option of the tool stray, not '<tool>'`, `error E0706: --freq is an option of the tools hf and field, not '<tool>'`, `error E0706: hf needs --freq <list>`, `error E0706: --suggest does not work with --compare or --save-baseline`; exit 2, `thermal`: `--t-end, --steady, --csv and --png-every are options of the tool thermal, not '<tool>'`, `thermal needs --t-end <s> or --steady`, `<option> must be a number > 0`, `--png-every <s> and --png-dir <dir> need each other`, `--png-every needs --t-end <s>`; exit 2, `peec`: `--reduce, --ports, --fmax and -o are options of the tool peec, not '<tool>'`, `peec needs --reduce <order>, --ports <plus>:<minus>,... and -o <model.cir>`, `--fmax must be from 1e-3 Hz to 1e15 Hz, got '<text>'` |
| E0707 | `error E0707: baseline '<path>' is not valid JSON: <reason>` |
| E0708 | `error E0708: cannot write baseline '<path>': <reason>` |
| E0709 | `error E0709: baseline '<path>' belongs to board '<a>', not '<b>'; delete the file if the board was renamed` (`--save-baseline`, `--compare`) |
| E0710 | `error E0710: loop '<name>' needs at least 3 pads` |
| E0711 | `error E0711: signal '<s>' not in '<file>'` (`--sim`): `current_signal` is no column of the file |
| E0712 | `error E0712: cannot read simulation result '<file>': <reason>` (`--sim`). For the column of a `current_signal` also `column '<c>' has no slope: it needs two rows at least 1 ps apart`, `line <n>, column '<c>': <value> is no finite number`, `column '<c>': the slope is too large for a number` |
| E0720 | `error E0720: '<ref>' is not a two-pad part`: a capacitor of a `[[decoupling]]` entry, or a capacitor or the inductor of a `[[hot_loop]]`, has not exactly 2 copper pads |
| E0721 | `error E0721: bad --assign value '<v>'; use CAP:IC` |
| E0730 | `error E0730: current_a must be > 0 for net '<net>'` (config of `crossings`) |
| E0740 | `error E0740: kelvin '<name>': shunt <ref> has <n> pads; need 2 or 4` |
| E0741 | `error E0741: kelvin '<name>': <key> needs exactly 2 pads`, key `sense` or `meas` |
| E0742 | `error E0742: kelvin --dc needs [[dc_source]] and [[dc_sink]] items in the config` (one of them is missing) |
| E0743 | `error E0743: kelvin '<name>': no dc_element for shunt <ref>` (`--dc`: no element between two pads of the shunt) |
| E0900 | `error E0900: no path from source '<name>' to any sink` (also when the config has no `[[dc_sink]]`) |
| E0901 | `error E0901: grid has <n> cells; raise grid_mm` (more than 50 million cells over all copper layers; `thermal`: 5 million). In `hf` the key is `peec_grid_mm` |
| E0902 | `error E0902: solver did not converge (residual <r>)`; no output file is written |
| E0903 | `dc` setup: `dc needs at least one [[dc_source]] in the config`, `'<name>' touches no copper (pad <REF.PAD>)` or `(area on <layer>)`, `'<a>' and '<b>' use the same copper`, `board has no copper layer`, `board has no copper`; `thermal`: `fixed_temperature '<name>' touches no cell of the board`, `'<a>' and '<b>' hold the same place`, `heat_source '<ref>' has no area on the board`, `no steady state: no heat leaves the board (...)`, `<save_every or --png-every> must not be below dt (<s> s)`, `<n> time steps; raise dt`, `<n> images; raise --png-every`, `the view needs <n> temperatures; raise save_every or grid_mm` |
| E0904 | `error E0904: cannot write '<path>': <reason>` (`--loss-out`, `--png`; `thermal`: `--csv`, `--png-dir`, `--view`) |
| E0910 | `error E0910: electro-thermal coupling did not converge at t = <s> s` (or `in the steady state`): 50 rounds were not enough. The CSV holds all steps before. `scenario`: `no time step fits the fuses at t = <s> s`, no step was short enough for the elements |
| E0911 | `error E0911: temperature <T> °C at (<x>, <y>) mm; model not valid`: above 1000 °C. The CSV holds all steps before |
| E0912 | `error E0912: dt must be > 0` |
| E0940 | `error E0940: reference net '<net>' not found` |
| E0941 | `error E0941: reference net '<net>' carries no current (no path to a sink)` |
| E0942 | `error E0942: cannot write '<path>': <reason>` (`field`: `--view`, `--png-dir`) |
| E0943 | `error E0943: near-field height must be > 0 mm above the copper` (`field --freq` with `[field] nearfield_mm` 0 or below; without `--freq` the value is not used) |
| E0944 | `error E0944: no frequency given` (`field --freq` with an empty list) |
| E0950 | `error E0950: PEEC matrix needs <n> GB (limit 4 GB); raise peec_grid_mm to at least <x> mm` (`hf`, before the matrices are made) |
| E0951 | `error E0951: frequency must be >= 0 Hz` (`hf --freq`) |
| E1140 | `error E1140: --reduce <order> not below network size <n>` (`peec`, exit 2; `<n>` = segments) |
| E1141 | `error E1141: port '<name>' not found on board` (`peec --ports`) |
| E1142 | `error E1142: reduction failed at order <k>: <reason>`; reasons `order below the number of ports (<p>)`, `Krylov space exhausted (all new vectors deflated)`, `reduced network matrix singular`, `network matrix singular` |
| E1143 | `error E1143: port '<entry>' needs the form <plus>:<minus>`, `... has the same terminal at both ends`, `... is given twice`, `port '<p>:<m>': '<p>' and '<m>' are the same copper node`, `... are not connected by copper`, `port '<p>:<m>' closes a loop with the ports before it: its voltage follows from them` |
| E1144 | `error E1144: model not passive: Re(Z) has eigenvalue <λ> ohm at <f> Hz`, `error E1144: model singular at <f> Hz` (`peec`, no file written) |
| E1145 | `error E1145: cannot write model '<path>': <reason>` |
| E0952 | `error E0952: cannot read --freq '<text>'; use a list of frequencies in Hz or log:<from>:<to>:<per_decade>`, `error E0952: --freq gives <n> frequencies (limit 1000)` |
| E0960 | `error E0960: --delta-t must be in (0, 100] K`, exit 2 |
| E1320 | `error E1320: pad '<REF.PAD>' not found on the board`: a pin of `power_pins` |
| E1321 | `error E1321: cannot use part file '<part>' of <ref>: <code>: <problem>`: the first error of the part file of an `[[ic]]` (`decoupling`) |
| E1325 | `error E1325: board has unsaved changes in KiCad; save or close it first` (`--apply`). Nothing changed |
| E1326 | `error E1326: cannot write backup '<file>': <reason>` (`--apply`). Nothing changed |
| E1327 | `error E1327: --apply needs '<board>' open in KiCad: <reason>`. Nothing changed |
| E1328 | `error E1328: cannot move <ref>: <reason>; <n> moved in KiCad, not saved: undo them there with Ctrl+Z` or `...; nothing was moved`, `error E1328: KiCad did not save the board: <reason>; the capacitors are moved there, the board before is in '<backup>'` (`--apply`). The board file is as before |
| E1380 | `error E1380: net '<net>' not on the board` (`stray`: `--victims` or `[[sensitive]]`) |
| E1381 | `error E1381: cannot use part file '<part>' of <ref>: <code>: <problem>` (`stray`: the first error of the part file) |
| E1480 | `error E1480: coil '<name>': no copper path from <from> to <to>`: also when an end touches no copper |
| E1481 | `error E1481: coil '<name>': <from> is on net '<a>', <to> on net '<b>'` |
| E1484 | `error E1484: coil '<name>' has <n> conductor pieces (limit <m>); raise grid_mm`; with `parasitics=` in a netlist `net '<net>' has ...`, also `... and <p> parts (limit <m> as a product)` |
| E1485 | `error E1485: coil '<name>': both ends touch the nets '<a>' and '<b>'; make the areas smaller` |
| E1486 | `error E1486: coil '<name>': grid_mm <h> closes a gap of <w> mm in the copper on <layer> at (<x>, <y>); lower grid_mm` or `error E1486: coil '<name>': <end> holds no copper cell at grid_mm <h>; lower grid_mm or make the area larger` |
| E1487 | `error E1487: cannot write '<path>': <reason>` or `error E1487: no coil to write to '<path>': no [[coil]] in the config` (`--netlist`) |
| E1550 | `error E1550: parasitics: net '<net>' is not on the board`: only in a simulation with `parasitics=selected` or `full` |
| E1551 | `error E1551: capacitance needs the stack-up of the board: <what> is missing`: only in a simulation with `parasitics=` and `[parasitics] capacitance` |

KiCad 10 check: `(version n)` with `n >= 20250000`. KiCad 9.0 writes
20241229, KiCad 10.0.8 writes 20260206.

## What is read

Units mm, angles in degrees as in the file. Unknown tokens are skipped.

- Footprints: reference, library name, position, rotation, side (`B.Cu` =
  back).
- Pads: number, net, kind, shape, size, drill, layers, absolute position:
  footprint position plus the local offset rotated by the footprint angle
  (`x' = x cos a + y sin a`, `y' = -x sin a + y cos a`, as KiCad). Back-side
  pads are stored mirrored in the file already.
- Tracks (`segment`) and arc tracks (`arc`, length from start, mid, end),
  vias, zones (copper zones; rule areas are not counted), copper layers
  (`signal`, `power`, `mixed`, `jumper`) with stackup thickness if given,
  board thickness.
- Board outline: box of all `Edge.Cuts` shapes (lines, rectangles, arcs,
  circles, polygons; also inside footprints), centre lines without line
  width.
- Nets: KiCad 10 writes them by name, `(net "VCC")`.

## Names (addressing)

The same for every tool:

- pad: `REF.PAD`, e.g. `U3.7`
- net: name as in the board, e.g. `/SDA`, `GND`
- footprint: reference, e.g. `U3`

Unknown name: E0703.

## Config file `lohuwika-layout.toml`

```toml
[compare]
same_percent = 1.0          # below this change a value is "same"; default 1

[[info.entry]]              # entries of a tool: [[<tool>.entry]]
name = "power"              # unique over all entries and groups
nets = ["VCC", "GND"]       # optional
pads = ["U1.8"]             # optional
refs = ["C1"]               # optional

[[group]]
name = "a"
members = ["power"]         # entry names
```

Any other key: E0702 with file and line. Wrong type, missing or duplicate
`name`: E0705. Names are unique over entries, groups and the `dc` items below.

The name of a group is part of the file name of its [baseline](#baseline---save-baseline---compare). So
`..`, `/`, `\`, `:`, `*`, `?`, `"`, `<`, `>`, `|` and control characters in it are E0705, and so are two groups
whose names differ only in case. The rule is the same on every system (LoHuWiKa#306).

Tool `hf` (LoHuWiKa#049) uses the `[dc]` items below and:

```toml
[hf]
peec_grid_mm = 0.5          # segment size of the PEEC model; default 0.5
```

Tool `dc` (LoHuWiKa#036):

```toml
[dc]
grid_mm = 0.25              # cell size; default 0.25
plating_um = 25             # via plating; default 25
temperature_c = 20          # copper temperature everywhere; default 20
max_iterations = 100000     # solver limit before E0902; default 100000

[[dc_source]]
name = "in"
pad = "J1.1"                # the whole pad, all its copper layers
current = 200.0             # A into the copper; or voltage = 12.0 (V, fixed)

[[dc_sink]]
name = "fuse1"
pad = "F1.1"
voltage = 0.0               # default 0 V
resistance = 0.002          # optional: ohm from the pad to that voltage

[[dc_sink]]
name = "screw"
layer = "B.Cu"              # instead of pad: every copper cell of the layer
from = [10.0, 20.0]         # whose centre lies in this box (mm)
to = [14.0, 24.0]

[[dc_element]]
name = "R5"                 # a part between two pads
pads = ["R5.1", "R5.2"]
resistance = 0.01
```

A source has `current` or `voltage`, never both, and no `resistance`. A sink
has no `current`. Unknown pad or layer: E0703.

Tool `crossings` (LoHuWiKa#035):

```toml
[crossings]
default_width_mm = 0.25     # stick width; default 0.25
clearance_mm = 0.2          # smallest free distance; default 0.2, may be 0
copper_um = 35              # for current_a; default 35
delta_t_k = 10              # for current_a; default 10
exclude_nets = ["GND"]      # in addition to all nets with a zone

[[crossings.class]]
name = "power"
nets = ["VCC", "/SW"]       # needed
width_mm = 1.0              # one of the two is needed; both: the larger width counts
current_a = 5.0             # width from IPC-2221, outer layer
```

Tool `field` (LoHuWiKa#046) uses the `dc` items above and:

```toml
[field]
ref_net = "GND"             # 0 mV at the lowest voltage of this net; default: the first sink
via_limit_a = 1.0           # A for a 0.3 mm drill, scaled with the drill; default 1.0
neck_factor = 5.0           # neck: |J| above this times the median of the net; default 5
nearfield_mm = 1.0          # --freq: height of the near-field plane above the top copper; default 1
```

Tool `kelvin` (LoHuWiKa#085), one entry per shunt; `--suggest` writes them:

```toml
[[kelvin]]
name = "motor"
shunt = "R1"                    # 2 pads, or 4 with own sense pads
sense = ["NT1.2", "NT2.2"]      # optional: pads where the sense nets start
meas = ["U1.1", "U1.2"]         # optional: pads of the measuring part, for the pair check
center_tol = 0.15               # tap from the edge middle, part of the edge length; default 0.15
max_gap_mm = 1.0                # default 1.0
max_length_diff_mm = 2.0        # default 2.0
max_pair_area_mm2 = 10.0        # default 10.0
max_error_pct = 1.0             # --dc: largest sense error; default 1.0

[[sense]]                       # voltage tap, only for --dc
name = "feedback"
tap = "R71.2"                   # pad that measures
ref = "C3.1"                    # pad where the voltage is meant
gnd_tap = "R72.2"               # optional, only together with gnd_ref
gnd_ref = "U3.4"
max_error_mv = 5.0              # default 5.0
```

`--dc` also uses the `dc` items above.

Tool `loops` (LoHuWiKa#033), one entry per current loop:

```toml
[[loop]]
name = "hot loop"
pads = ["C1.1", "Q1.D", "Q1.S", "Q2.D", "Q2.S", "C1.2"]  # in the order of the current, at least 3
max_area_mm2 = 40               # optional: finding above it
current_signal = "i(q1)"        # optional: column of the --sim file
default_width_mm = 0.25         # track width for the estimate where there is no track; default 0.25
```

Tool `decoupling` (LoHuWiKa#034), one entry per capacitor; `--assign --save-config` writes them:

```toml
[[decoupling]]
cap = "C5"                      # a part with 2 pads
ic = "U3"
power_pin = "U3.7"              # optional: supply pin; default: the nearest on the net of the capacitor
gnd_pin = "U3.8"                # optional: ground pin; same default

[decoupling_rules]              # optional
good_distance_mm = 2.0          # default 2.0
good_area_mm2 = 10.0            # default 10.0
ok_distance_mm = 5.0            # default 5.0, not below good_distance_mm
ok_area_mm2 = 30.0              # default 30.0, not below good_area_mm2
```

The same tool with a list of pins, DC-DC converters and reference layouts (LoHuWiKa#101):

```toml
[[decoupling]]                  # one row per pin
ic = "U1"
power_pins = ["U1.1", "U1.24", "U1.36"]
caps = ["C1", "C2", "C3"]       # one per pin, in this order; or cap = "C1" for all pins
gnd_pin = "U1.8"                # optional, for all pins

[[decoupling]]
ic = "U2"
power_pins = ["U2.1", "U2.14"]
caps = ["C7", "C8", "C9"]
shared = true                   # for every pin the nearest capacitor of the list

[[decoupling]]
cap = "C20"
ic = "U5"
role = "vin"                    # optional: role in the reference layout; not with power_pins

[[hot_loop]]                    # buck converter with its switches in the IC
ic = "U5"
input_cap = "C20"
vin_pin = "U5.3"
gnd_pin = "U5.4"
switch_pin = "U5.8"             # these three together: also the output loop
inductor = "L1"
output_cap = "C21"

[hot_loop_rules]                # optional
good_area_mm2 = 20.0            # default 20.0
ok_area_mm2 = 50.0              # default 50.0, not below good_area_mm2

[[ic]]
ref = "U5"
part = "parts/my_buck.toml"     # part file of the library, relative to this file
```

With `power_pins` the names are `<cap>:<REF.PAD>` (`C1:U1.1`), with a shared list `<cap>+<cap>:<REF.PAD>`
(`C7+C8+C9:U2.1`). A hot loop is `hot:<input_cap>:<vin_pin>` (`hot:C20:U5.3`).

The name of an entry for `[[group]]` is `<cap>:<ic>`, for example `C5:U3`.

Tool `stray` (LoHuWiKa#110), one `[[inductor]]` per inductor and one `[[sensitive]]` per net:

```toml
[[sensitive]]
net = "FB"                      # a net that must stay quiet

[[inductor]]
ref = "L1"                      # also its name for [[group]]
part = "parts/my_inductor.toml" # part file with [inductor], relative to this file
ripple_a = 1.0                  # ripple current, peak-to-peak; only together with f_hz
f_hz = 500e3
current_signal = "i(l1)"        # optional: column of the --sim file; wins over ripple_a with --sim
body_mm = [10.0, 10.0]          # optional: size of the body, x and y of the footprint; default: box around the pads
height_mm = 5.0                 # optional: default half of the smaller side of the body
gap_height_mm = 0.0             # optional: height of the air gap above the board, for gap_too_close; default 0, the worst case

[stray]                         # optional
gap_factor = 3.0                # smallest distance of copper to an air gap, in gap widths; default 3
outer_gap_mm = 10.0             # smallest distance of a victim to a gap in an outer leg; default 10
```

`lohuwika live` (LoHuWiKa#113, [live.md](live.md#live-layout-lohuwika-live)), one entry per element of the netlist
that gets its value from the layout:

```toml
[[live.param]]
element = "R7"                  # name in the netlist
source = "dc:J1.1:U3.4"         # a resistor: ohm of the copper between two pads

[[live.param]]
element = "L2"
source = "loop:hot loop"        # an inductor: inductance of the [[loop]] with this name
```

`dc:` calculates as the tool `dc` with the settings in `[dc]`, but without the `dc_source`, `dc_sink` and
`dc_element` items. `loop:` takes `L_nH` along the copper, before the loop is routed the one through the pads.
Another `source`, an element given twice or a missing `[[loop]]` is E0705, an unknown pad E0703. `lohuwika layout`
checks these entries too, but does not use them.

Tool `coil` (LoHuWiKa#178), one entry per coil. `[dc]` gives `grid_mm`, `plating_um` and `temperature_c`:

```toml
[[coil]]
name = "ant"                    # letters, digits, _ and -; also the name in a netlist
from = "L1.1"                   # a pad
to = { layer = "B.Cu", from = [2, 16], to = [3, 17] }  # or an area
use = ["tracks", "zones"]       # optional: which copper counts; default both. Pads and vias always count
```

Two names that differ only in case are an error (E0705): netlists take them as the same.

`[parasitics]` (LoHuWiKa#360) is for simulations with `.board "<file>" parasitics=selected`
([pcb-coils.md](pcb-coils.md#traces-parasitics)). The layout tools check the table, but do not use it:

```toml
[parasitics]
nets = ["OUT", "/SW"]           # names as on the board; their traces get resistance and inductance
capacitance = "off"             # "plane": also the capacitance to planes; "full": and between parallel traces
```

## JSON (`--json`)

One object, keys sorted, numbers in mm, degrees, mm2 and percent always with
4 decimals, counts as integers. Same input gives byte-identical output.

| Field | Meaning |
|---|---|
| `tool` | tool name |
| `board`, `config` | file names only (no directories); `config` null without config |
| `board_sha256`, `config_sha256` | SHA-256 of the files; `config_sha256` null without config |
| `group` | `--group` or null |
| `results` | tool values (below), an object; for `kelvin` and `loops` a list. Lists are ordered worst first |
| `findings` | list of `{kind, item, message}` |
| `warnings` | list of texts |
| `detail` | `full` or `summary` |
| `truncated` | true when `summary` shortened a list |
| `hint` | `use --detail full` when truncated, else null |
| `compare` | only with `--compare`: `{baseline, same_percent}` |

### `info` results

| Key | Content |
|---|---|
| `counts` | `footprints`, `pads`, `nets`, `tracks` (with arcs), `arcs`, `vias`, `zones`, `copper_layers`, `findings` |
| `file_version` | `(version n)` of the file |
| `board` | `width_mm`, `height_mm`, `min_x_mm`, `min_y_mm`, `max_x_mm`, `max_y_mm`, `thickness_mm`; null without outline (warning `no board outline (Edge.Cuts): board size unknown`) |
| `layers` | copper layers: `name`, `type`, `thickness_mm` |
| `nets` | `name`, `pads`, `tracks`, `vias`, `track_length_mm`; longest tracks first |
| `footprints` | `ref`, `footprint`, `x_mm`, `y_mm`, `rotation_deg`, `side`, `pads`; by reference (R2 before R10) |
| `zones` | `name` (`net@layers`), `net`, `layers`, `outline_area_mm2`; largest first |
| `entries` | config entries (of `--group`): `name`, `pads` (distinct pads of its nets, pads and refs), `track_length_mm`, `vias` (of its nets) |

Findings of `info`: `pad_without_net`, `pad <REF.PAD> has no net`, for every
pad with a number that is not `np_thru_hole`.

## Summary (`--detail summary`)

Same fields. `findings` and every list in `results`, at any depth, keep their first 10
entries (lists are ordered worst first). `counts` keep the full totals. Then
`truncated: true` and `hint: "use --detail full"`. Nothing is cut silently.

## Baseline (`--save-baseline`, `--compare`)

- File: `.lohuwika-layout/baseline-<tool>.json` next to the board, with group
  `.lohuwika-layout/baseline-<tool>-<group>.json`. Content: the full JSON
  answer (`detail` `full`, no compare fields).
- All boards of a folder share this file. When its `board` is another one, `--save-baseline` and `--compare`
  stop with E0709, and nothing is written (LoHuWiKa#306). After a rename of the board, delete the file. A
  baseline without `board` is accepted.
- `--compare` replaces every number in `results` by
  `{baseline, now, delta, delta_percent, trend}`.
- `delta_percent` = `(now - baseline) / |baseline| * 100`; null when the
  baseline is 0 and `now` is not.
- `trend`: `same` when `delta` is 0 or `|delta_percent| < same_percent`. Otherwise by the
  tool's direction for that value: `better` or `worse`. Values without a
  direction (all of `info`): `changed`. List entries only in the new answer:
  `new`; only in the baseline: `gone` (appended).
- Both sides are compared with the 4 decimals of the JSON answer.
- Lists are matched by `name`, `ref` or `item`; entries with the same key in
  their order. Lists without such a key (`hotspots` of `field`) are matched
  by position.
- Board or config changed since the baseline (SHA-256 differs): warning
  `board changed since baseline (sha256 differs)` or
  `config changed since baseline (sha256 differs)`. This is the normal case,
  not an error.
- `--save-baseline` together with `--compare`: compares with the old
  baseline, then saves the new one.

## Tool `dc`: DC current in the copper (LoHuWiKa#036)

Model:

- Grid of square cells (`grid_mm`) over the board outline (without outline:
  over all copper), one plane per copper layer in physical order (`F.Cu`,
  `In1.Cu`, ..., `B.Cu`). A cell is copper when its centre lies in a pad, via
  land, track (arcs in pieces of at most half a cell) or zone fill
  (`filled_polygon`; an unfilled zone uses its outline and gives a warning).
  Each copper cell belongs to one net; cells of different nets never conduct.
  Narrow tracks also mark the cells under their centre line, so they stay
  connected (warning when narrower than 2 cells).
- Neighbour cells of one net are joined by the sheet conductance `σ·t`
  (copper σ = 5.96·10⁷ S/m at 20 °C, thickness from the stackup, else 35 µm).
  Different temperatures of two cells: harmonic mean.
- Pads, via lands (one per layer) and source/sink areas are ideal conductors.
  From such a group to a free cell the distance is half a cell. Rounded pad
  corners count as rectangle corners. Thru-hole pads join all their layers.
- Via barrels between neighbouring layers: `R = ρ·h / (π·(r_o² − r_i²))`,
  `r_o` = drill / 2, `r_i` = `r_o` − plating, `h` = board thickness /
  (copper layers − 1).
- `ρ(T) = ρ20·(1 + 0.00393·(T − 20 °C))`. `lohuwika_layout::dc::solve` takes a
  temperature per cell (LoHuWiKa#037).
- Copper not connected to a sink is not solved (no voltage, no current).
- Solver: conjugate gradients with Jacobi preconditioner, relative residual
  10⁻¹³ (10⁻¹⁰ accepted when round-off stops it earlier). Fixed order: same
  input, same numbers.

Results (units A, mV, mW, A/mm²). R3 of LoHuWiKa#036 asked for V and W; the
JSON writes 4 decimals, so 4.794 mV would be `0.0048` V. Henry agreed to mV
and mW on 2026-12-09; the API (`dc::Solution`) holds V and W.


| Key | Content |
|---|---|
| `grid` | `grid_mm`, `nx`, `ny`, `layers`, `copper_cells`, `unknowns`, `iterations` |
| `temperature_c` | from the config |
| `sources`, `sinks` | `name`, `current_a` (source: into the copper; sink: out of it), `voltage_mv`; largest current first |
| `elements` | `name`, `current_a` (from the first to the second pad), `voltage_drop_mv`, `loss_mw`; largest current first |
| `pads` | `name` (`REF.PAD`), `voltage_mv` of every pad on solved copper; highest first |
| `max_current_density_a_mm2`, `max_current_density_at` | largest density of a free copper cell and its `layer`, `x_mm`, `y_mm` (cell centre) |
| `copper_loss_mw` | loss in copper and via barrels (parts not included) |
| `conservation_error_ppb` | `|Σ in − Σ out| / Σ |in|` in parts per 10⁹ |

`--compare` directions: `max_current_density_a_mm2`, `copper_loss_mw`,
`loss_mw` and `conservation_error_ppb` lower is better; all others `changed`.

`--loss-out <file>`: first line one JSON object (`format`
`lohuwika-dc-loss`, `version` 1, `unit` `W`, `order` `layer,y,x`, `grid_mm`,
`origin_mm` [x, y] of the grid corner, `nx`, `ny`, `layers`, `cells`), then
`cells` little-endian f64 values: loss per cell in W. Each conductance gives
half its loss to each of its two cells.

`--png <file>`: one image per copper layer, one pixel per cell, layers one
below the other with 4 grey rows between. Grey: no copper; black to red to
yellow: current density 0 to the largest, square-root scale. Pads, vias and
areas show black (ideal conductors).

### Track width check (`--ipc-check`)

LoHuWiKa#068. Quick plausibility check with the currents that `dc` found:

```sh
lohuwika layout dc board.kicad_pcb --ipc-check --delta-t 20 --strict
```

- **Current:** the flux through a cut across the track at the centre of the segment. When a
  pad, via or source/sink area covers the centre, the next free place on the segment counts.
  A segment that they cover completely is not checked (warning with the number).
- **Required width:** `A = (I / (k · ΔT^0.44))^(1 / 0.725)` in mil², width = A / copper
  thickness. `k` = 0.048 on the first and last copper layer, 0.024 on inner layers. Source:
  IPC-2221, formula of the current-carrying capacity charts; the same function as
  [`lohuwika calc trace-width`](calc.md#trace-width).
- **Copper thickness** from the stack-up. Without it: 35 µm and the warning
  `no copper thickness in stack-up: 35 µm assumed`.
- **Result:** `ipc_check`, one entry per track segment on solved copper, largest ratio of
  required to actual width first: `net`, `layer`, `x_mm`, `y_mm` (the cut), `current_a`,
  `required_mm`, `actual_mm`, `ok`.
- **Finding** `ipc2221_width` when the track is narrower:
  `track <net> <layer> at (<x>, <y>): <I> A needs <req> mm (IPC-2221, ΔT <dT> K), has <act> mm`.
- **Exit code:** 0 also with findings; with `--strict` 3.

Limits: IPC-2221 is conservative. It describes one straight track without planes or neighbours.
Zones are not checked. Where a zone lies on a track, only the current within the track width
counts. IPC-2152 is not used.

## Tool `hf`: high-frequency current (PEEC, LoHuWiKa#049)

`lohuwika layout hf <board> --config <file> --freq <list>`: the current in the copper per frequency,
with resistance and inductance (`(R + jωL)·I = V`). At high frequency the return current runs under
the signal track, at low frequency it takes the path of least resistance.

Model:

- Copper, ports (`[[dc_source]]`, `[[dc_sink]]`), parts (`[[dc_element]]`), plating and temperature
  as in `dc`, on a grid of `peec_grid_mm` instead of `grid_mm`.
- Every conductance of `dc` between two cells is a segment: a bar `h × h × t` from one cell centre
  to the next, along x or y, with the resistance of `dc`. Via barrels are segments along z.
- Partial self and mutual inductances of all parallel segments, also across layers: mean of `1/r`
  over both bars, closed form of Hoer and Love for the squares, Gauss sums over the thickness,
  multipole series beyond 10 sizes. Via barrels: filament formula of Grover, the drill radius as
  the distance of a barrel to itself. Segments at right angles do not couple. Layers lie at equal
  steps over the board thickness, as in `dc`.
- Parts are resistors. No capacitance (later). Copper without a sink carries no current, also no
  eddy current.
- Solver per frequency: dense complex `L D Lᵀ` of `R + jωL` and LU of the node matrix, one thread.
  Same input, same bytes.
- Frequency 0 is the `dc` solution on the PEEC grid; no inductance matrix is made.
- Size guard (R5): before the grid, from the copper area (two segments per cell), and again with the
  real counts. Memory = inductance matrix (packed, 8 bytes) + the larger of its Cholesky factor
  (8 bytes) or impedance matrix (packed, 16 bytes) with the node matrix (full, 16 bytes). Over 4 GB
  (10⁹ bytes each): E0950. The hint scales the grid with the fourth root and rounds up to 0.01 mm.
- Condition number (1-norm, Hager-Higham estimate) of the inductance matrix over 10¹²: warning
  `PEEC matrix ill-conditioned (cond <c>); results may be inaccurate`. A matrix that is not
  positive definite in floating point (for example two identical layers) gives `cond inf`.
- Time: about 2 s per frequency for 1000 segments on one core (release build); it grows with the third
  power of the segment count.

Results (units mA, mV, A/mm², degrees, mm):

| Key | Content |
|---|---|
| `grid` | `peec_grid_mm`, `nx`, `ny`, `layers`, `segments`, `unknowns` (node voltages), `matrix_gb`, `inductance_condition` (`null` without a frequency above 0, or when infinite) |
| `frequencies` | one object per frequency, in the order of `--freq` |
| `frequencies[].freq_hz` | the frequency |
| `frequencies[].ports` | `name`, `kind` (`source`, `sink`), `current_ma`, `current_re_ma`, `current_im_ma`, `current_phase_deg`, `voltage_mv`, `voltage_re_mv`, `voltage_im_mv`; config order. Current as in `dc`: source into the copper, sink out of it |
| `frequencies[].segments` | `layer`, `dir` (`x`, `y`, `z`), `x_mm`, `y_mm` (centre of the segment), `current_ma`, `current_re_ma`, `current_im_ma` (in +x, +y, or from `layer` to `to_layer`); z also `to_layer`, `via` (index in the board's via list) |
| `frequencies[].cells` | every solved copper cell: `layer`, `x_mm`, `y_mm`, `j_a_mm2` (`sqrt(|Jx|² + |Jy|²)`, 0 in pads, via lands, areas), `phase_deg` (phase of the larger of `Jx`, `Jy`) |
| `frequencies[].max_current_density_a_mm2`, `max_current_density_at` | as in `dc` |

The impedance between two ports follows from the voltages: a source of 1 A gives `Z` in mΩ as its
`voltage_re_mv` and `voltage_im_mv`. `--compare`: all values `changed`.

## Tool `peec`: reduced model of the board network (PRIMA, LoHuWiKa#080)

`lohuwika layout peec <board> --config <file> --reduce <q> --ports <p1>:<m1>,... [--fmax <Hz>] -o <model.cir>`:
a small passive SPICE subcircuit with the port impedance `Z(f)` of the PEEC network of `hf`.

Network:

- The `hf` network (segments with `R` and partial `L`, parts as resistors), on `peec_grid_mm`, with
  the size guard E0950. No capacitance: `hf` has none (LoHuWiKa#049). The model is `R` and `L` only.
- Each port is a pair of terminals: a pad `REF.PAD` or the name of a `[[dc_source]]`/`[[dc_sink]]`
  area. Port current flows into `plus` and out of `minus`. Both ends must be different copper nodes
  on the same piece of copper. A port that closes a loop with the ports before it (`A:B,B:A`) is
  E1143. Two names of one copper node (a source and its pad) are one pin with the first name. Two ports on one piece of copper without a common terminal (`A:B,C:D`): the model keeps
  their coupling, but no connection between them; one warning. The `[[dc_source]]`/`[[dc_sink]]` currents are not used.
- The size guard counts the factors of all shifts in use (up to 8, one per `ports` states), as
  they stay in memory.
- The minus terminal of the first port on each piece of copper is the reference of that piece.

Reduction (multipoint PRIMA, split congruence as in SPRIM):

- Network `(G + sC) x = B u`, `y = Bᵀ x`, `x` = node voltages and segment currents; passive form.
- Block Arnoldi at 7 shifts: `s = 0` and `2π·fmax·10⁻ᵏ`, `k = 0..6`, in turn. Only the current
  parts are kept; each is projected onto the currents that meet Kirchhoff's law at all nodes that
  are not ports or parts (orthogonal projection, twice), then orthogonalised (Gram-Schmidt, twice,
  deflation below 10⁻¹⁰). There are as many independent currents as segments minus nodes that are
  not ports or parts; a higher order is E1142.
- Voltage basis: the port and part nodes. Congruence with `diag(W, V)` keeps passivity and the
  first moments at every shift. `--reduce` = number of current states; the model has
  `node_voltages + order` states. Network size (E1140) = number of segments.
- Check: smallest eigenvalue of `Re Z` (Hermitian part) on 0 Hz and 50 points per decade from
  `fmax·10⁻⁶` to `10·fmax` (352 points). Below `−10⁻⁹·max|Z|`: E1144, no file.
- Error: max over 0 Hz and 5 points per decade from `fmax·10⁻⁶` to `fmax` of
  `20·log10(1 + |Zr_ij − Z_ij| / sqrt(|Z_ii|·|Z_jj|))` dB, against the full network. It is relative to the own impedances: a transfer
  impedance much smaller than them can be wrong by more.

Model file: `.subckt peec_<stem of -o> <pins>` with pins `p_<terminal>` (characters other than
letters, digits and `_` become `_`; names that differ only in case get a number), in the order of
first use. Only `C` and linear `G` (VCCS)
elements, so `lohuwika run` reads it: one capacitor per state, the port current on an internal node
`u<k>` (1 V = 1 A). Values with full precision. Comment lines name board, order, ports and error.
Same input, same file.

Results:

| Key | Content |
|---|---|
| `network` | `peec_grid_mm`, `segments`, `nodes` (node voltages of the full network) |
| `reduced` | `order`, `node_voltages`, `dynamic_states`, `subcircuit`, `pins`, `ports` (`name`, `plus`, `minus`, `plus_pin`, `minus_pin`) |
| `fmax_hz`, `max_error_db`, `max_error_at_hz` | upper frequency, largest error and where |
| `errors` | `freq_hz`, `error_db` per grid point |
| `passivity` | `passive`, `frequencies`, `min_eigenvalue_ohm`, `at_hz` |
| `model`, `run_time_s` | file name of the model, run time |

## Tool `field`: current flow on the board (LoHuWiKa#046)

Solves as `dc` (same config, same errors, then no file written) and shows
where the current flows: the potential as colour, the current density
`J = −σ·∇V` as arrows. Voltage does not flow; current does.

Results (units A, mV, A/mm², mm):

| Key | Content |
|---|---|
| `reference` | `from` (`sink <name>` or `net <net>`), `voltage_mv`: absolute voltage shown as 0 mV |
| `layers` | `name`, `current` (false: only other nets or no copper; warning `no current on <layer>`) |
| `pads` | `name`, `current_a` from the pad into the copper around it (negative: out of it), without vias inside the pad; pads with current only; largest first |
| `areas` | same fields for the areas of `[[dc_source]]` and `[[dc_sink]]` (`from`/`to`): `name` of the source or sink; empty without areas |
| `hotspots.density` | the 10 largest |J| of free copper, at least 1 mm (and 2 cells) apart on a layer: `layer`, `x_mm`, `y_mm`, `density_a_mm2`, `net` |
| `hotspots.vias` | vias whose barrel current is above `via_limit_a · drill / 0.3 mm`: `via` (index in the board), `x_mm`, `y_mm`, `drill_mm`, `current_a`, `limit_a`, `net`; largest first |
| `hotspots.necks` | connected copper above `neck_factor` × the median |J| of its net (median over cells with current), one entry per area at its largest cell: as `density` plus `net_median_a_mm2`; at most 10, largest first |
| `hotspots.necks_total` | number of neck areas |
| `max_current_density_a_mm2` | as `dc` |

`--compare` directions: `density_a_mm2`, `current_a`, `necks_total` lower is
better; all others `changed`.

`--view <file>`: one HTML file, no network (a content security policy
forbids every request), no external script or font; plain JavaScript written
in this repository. Data inline: potential relative to the reference (mV),
`J` per cell (f32, base64), net and pad/via per cell, tracks, zone outlines,
vias, board outline. Same input gives byte-identical HTML.

- Layer buttons; a layer without current shows grey and the note
  `no current on <layer>`. Colour: blue (lowest) to white to red (highest
  potential); light grey: no copper; mid grey: copper without a path to a
  sink; dark grey: pads, via lands, areas (ideal conductors).
- Arrows: thinned to one per about 14 screen pixels; length by |J| on a log
  scale (3 decades, switch `log |J|` off for linear).
- Click: layer, position, net, V, |J|, direction (degrees, 0 = +x,
  counter-clockwise as seen on screen), track width when on a track.
- Click on a pad or via land: its current (into or out of the copper) and 64
  streamlines, started along the pad edge in proportion to the current that
  crosses it: along `J` from a pad that feeds the copper, against `J` to one
  that takes current out. They end in another pad or area; at a via land
  they go on at the land of the layer that passes the current on. Solid on
  the shown layer, dashed on others.
- File size: about 27 bytes per cell (a 100 mm × 100 mm 4-layer board at
  0.25 mm: about 17 MB). Above 50 MB: warning `view has <n> MB, more than
  50 MB; raise grid_mm for a smaller file`, the file is still written.
- Scripted checks (tests): `<file>#test=click:<layer>:<x>:<y>;...` writes the
  answers as JSON into `<pre id="test-out">`.

### High frequency (`--freq`, LoHuWiKa#047)

`lohuwika layout field <board> --freq <list> [--view <out.html>]`: the DC analysis above, plus per
frequency the current of the PEEC model of [`hf`](#tool-hf-high-frequency-current-peec-lohuwika049)
(same config, grid `peec_grid_mm`), the magnetic near field above the board and EMC hotspots. At DC
the return current takes the path of least resistance; at high frequency it runs under the track.
Gaps, slots and layer changes without a return via force large loops.

- `--freq`: syntax of `hf` (E0951, E0952), or `default` for 1 kHz, 1 MHz, 10 MHz, 100 MHz. Empty
  list (also only commas or spaces): E0944. Without `--freq` the tool is unchanged.
- Errors of `hf` (E0950 size guard, here also for 0 Hz alone; E0902) pass through. Nothing is written before all frequencies
  are solved.
- Near field (R3): `|H|` in A/m on a plane `nearfield_mm` above the top surface of the first copper
  layer, at every cell centre of the PEEC grid. Biot-Savart over all segments, each a filament on its
  centre line (cell centre to cell centre; via barrels along z), closed formula of a finite straight
  conductor, quasi-static; complex sum of the phasors, `|H| = sqrt(|Hx|² + |Hy|² + |Hz|²)` (peak
  values, as the currents). Height 0 or below: E0943.
- DC in the HF part is the `dc` solution on the PEEC grid (as `hf` at 0 Hz), so DC and a frequency
  compare cell by cell.

Hotspots per frequency (R4). "Carries current": at least 10 % of the largest port current
(assumed). Connected tracks of one net on one layer count as one track, up to a branch or a free
end; ends that overlap are connected. Tracks of the net that touch side by side are one conductor with
one current; "under it" then begins at its edges. Samples every grid step along it.

| `kind` | When | Fields |
|---|---|---|
| `return path` | The track carries current, the reference layer has copper under it, but less than 50 % of the track current (assumed) flows back under it on the other layers. "Under it": within 2 mm of the centre line, or within 3 times the distance to the reference layer if that is more (assumed; over a full plane the share within ±x is about 2/π · atan(x / distance)). Not closer than that to a free end, pad or via of the net on this layer, and not at a corner. One entry per run of samples, at the lowest share | `layer`, `net`, `plane_layer`, `return_share`, `length_mm`, `track_current_ma`, `x_mm`, `y_mm` |
| `slot crossing` | The track carries current over a gap of the reference layer: no copper under the samples, copper before and after; not the clearance of a via or pad of the net on the reference layer: land and 0.5 mm (assumed), or a hole around it with copper on all sides. At the middle of the gap | `layer`, `net`, `plane_layer`, `plane_net`, `gap_mm`, `track_current_ma`, `x_mm`, `y_mm` |
| `layer change` | A via barrel carries current, and no via or plated pad of a return net that spans the same layers is within 1 mm (centre to centre). Return nets: the nets of filled zones that are the reference of a track with current; without one, every other net. Vias of a return net give no entry | `via`, `net`, `from_layer`, `to_layer`, `current_ma`, `nearest_return_via_mm` (`null`: none), `x_mm`, `y_mm` |
| `near field` | Local maximum of `|H|` (above its 8 neighbours, not on the border, at least 1 % of the largest), at least 1 mm and 2 cells apart; at most 10, largest first | `h_a_m`, `x_mm`, `y_mm` |

Reference layer of a track: the nearest other copper layer with copper under at least half of its
samples. A track without one gets no `return path` or `slot crossing` entry. A current at a sample
is the sum of the segment currents over the line across the track; the return share is
`−Re(I_back · conj(I_track)) / |I_track|²`. Reference copper without a port has no calculated
current: one warning, no `return path` entry over it (not for
a track that crosses below: not a zone, shorter than the window). Over copper of its own net a track
gets no entry there: it carries a part of the same current.

Parallel tracks with current on the layer (also the legs of a meander): each side of the window ends
in the middle between two tracks, and the limit is 50 % of the share that a full plane carries there
(image of line currents). Tracks of the
plane net are no neighbours. Not checked, with a warning: neighbours closer than two grid steps, or
where this share is below 25 % (assumed). Not checked: samples beside a corner or an end of a neighbour.

Limits: the current inside pads, via lands and areas is not in the near field (one node each, no
segments) and not in the return share. Copper beside the track on its own layer does not count as
return path. Maxima of |H| on the border of the grid are not listed. A gap of the plane exactly at a branch of the
track gives no `slot crossing`.

Results: key `hf` (units mA, A/mm², A/m, mm):

| Key | Content |
|---|---|
| `hf.grid` | `peec_grid_mm`, `nx`, `ny`, `segments`, `unknowns`, `matrix_gb`, `inductance_condition`, as `hf` |
| `hf.nearfield_height_mm` | height of the field plane |
| `hf.frequencies[]` | in the order of `--freq`: `freq_hz`, `max_current_density_a_mm2`, `max_current_density_at` (`layer`, `x_mm`, `y_mm`), `max_h_a_m`, `max_h_at` (`x_mm`, `y_mm`), `hotspots` (table above, in its order) |

Viewer (`--view`): a selector `view` with `potential (DC)` (the view above) and one entry per
frequency, first frequency shown. In a frequency view, per cell: colour = phase (blue −90°, green 0°,
red +90°), arrows = |J| in the direction of the current at that phase. The phase `φ = arg(Jx² +
Jy²) / 2` is the one at which the real vector `Re(J·e^(−jφ))` is longest. Checkbox `DC` (R2): the DC
view on the PEEC grid instead of the chosen frequency, same drawing. Checkbox `|H| near field`:
colour = |H| over the largest |H| (blue, white, red). The legend shows the scale of what is drawn. Circles mark the hotspots. Click: view, layer,
position, |J|, phase, direction, |H|. Scripted checks: `#test=` also takes `view:<label>`
(`potential` or a label like `10 MHz`), `dc:on|off`, `near:on|off`, `probe:<layer>:<x>:<y>`; the
answers are in `hf.probes` (with the `legend` texts) of `<pre id="test-out">`. Data: per view `jx`, `jy`, `ph` (degrees), `hmap`
(f32, base64), `state` per cell (−1 no copper, 0 no path to a sink, 1 free copper, 2 pad, via land or
area). About 16 bytes per PEEC cell and view more. Same input gives byte-identical HTML and JSON (R5).

`--png-dir <dir>`: `<dir>/<layer>.png` per copper layer (directory created;
Henry 2026-12-09: `--png <file>` is a file in every tool):
colours as the view, 1 to 8 pixels per cell (long side about 1600 px),
black arrows every 16 px, length by the square root of |J| / largest |J|.

## Tool `crossings`: straight connections (LoHuWiKa#035)

Score for a placement, before routing. Every needed connection is a straight stick between
two pads. Fewer crossings mean fewer vias, jumpers or detours.

```sh
lohuwika layout crossings board.kicad_pcb --save-baseline
lohuwika layout crossings board.kicad_pcb --compare     # after moving parts
```

- **Sticks:** the shortest tree over the pads of a net (like the KiCad ratsnest). A net with
  n pads has n − 1 sticks. Tracks, vias and layers do not matter. Two pads in the same place:
  no stick, warning `zero-length stick in net '<net>'`.
- **Width:** `default_width_mm`, or `width_mm` / `current_a` of a `[[crossings.class]]`. From the
  current: IPC-2221, the same function as [`lohuwika calc trace-width`](calc.md#trace-width).
  A net in several classes gets the largest width.
- **Left out:** nets with a copper zone, and `exclude_nets`.
- **Crossing:** the centre lines of two sticks of different nets meet. Two sticks on one line
  that overlap count as one crossing.
- **Collision:** no crossing, but the distance of the centre lines is below half of both widths
  plus `clearance_mm`.

| Key | Content |
|---|---|
| `crossings`, `collisions` | number of pairs |
| `sticks`, `total_length_mm` | all sticks |
| `nets` | `name`, `pads`, `sticks`, `width_mm`, `length_mm`, `crossings`, `collisions`; most crossings first |
| `worst` | at most 20 pairs, crossings first, then the largest missing distance: `name` (`<net> <pad>-<pad> / <net> <pad>-<pad>`), `kind` (`crossing` or `collision`), `x_mm`, `y_mm`, `distance_mm`, `missing_mm` |
| `excluded_nets` | names of the nets left out |

`--compare` directions: `crossings`, `collisions`, `total_length_mm`, `length_mm` lower is better;
all others `changed`.

**Limit:** the number of crossings is not the number of vias the board needs. Real tracks bend
and change layers. Use it to compare two versions of a placement, not as an absolute value.

## Tool `kelvin`: sense connection of shunts (LoHuWiKa#085)

Checks where the sense tracks leave the pads of a current shunt and how they run to the measuring
part. The rule, the reasons and a fix for every finding: [kelvin.md](../layout/kelvin.md).

```sh
lohuwika layout kelvin board.kicad_pcb --suggest    # entries for the config
lohuwika layout kelvin board.kicad_pcb
```

- **Tap:** the centre of the area that a net tie (`net_tie_pad_groups`) shares with the shunt pad.
  Without a net tie: the end, inside the shunt pad, of the shortest way of tracks from the sense pad
  (`sense`, else `meas`, else the other pad of a net tie). `sense` and `meas` may be in any order; the nets decide.
- **Own track:** the way carries only the sense signal when no branch outside of the shunt pad leads
  to a pad that is not in `sense` or `meas`, and no zone of the net covers it. Else `kelvin_shared_net`.
- **Position:** the inner edge is the pad edge that faces the other shunt pad. `offset_pct` is the
  distance from its middle in percent of its length, `depth_mm` the distance into the pad.
- **4 pads:** the taps are the two pads on the nets of `sense` or `meas`, else the two smaller pads.
  Position is not checked.
- **Pair:** both ways from the tap to the `meas` pads. `gap_mm`: mean distance of points every 0.1 mm
  on the shorter way to the other way. `area_mm2`: area between the ways, seen from above. Without `meas`: warning
  `shunt <ref>: no meas pads; sense pair not checked`. Without a way of tracks: warning
  `shunt <ref>: no track to meas pad <pad>; sense pair not checked`.
- **No entry in the config:** warning `no kelvin entries in config; try --suggest`, exit 0.

`results` is a list, the shunt with the most findings first:

| Key | Content |
|---|---|
| `name`, `shunt` | from the config |
| `taps` | two entries `pad`, `x_mm`, `y_mm`, `offset_pct`, `depth_mm`; null without a tap, the last two also for 4 pads; empty when the sense pads of 4 pads are not clear |
| `pair` | `len1_mm`, `len2_mm`, `diff_mm`, `gap_mm`, `area_mm2`; null when not checked |
| `ok` | true without a finding |

| Finding | Message |
|---|---|
| `kelvin_tap_position` | `shunt <ref> pad <n>: tap <o> % off the inner edge middle, <d> mm inside (limit <l> %, 0.5000 mm)` |
| `kelvin_asymmetric` | `shunt <ref>: taps not symmetric (<o1> % / <o2> %)`; the sign tells the side |
| `kelvin_pair_gap`, `kelvin_pair_length`, `kelvin_pair_area` | `shunt <ref>: sense pair <gap, length difference or area> <value> exceeds <limit>` |
| `kelvin_shared_net` | `shunt <ref>: sense pad <p> is on current net <net>; tap position unknown, use a net tie or a 4-terminal shunt` |
| `kelvin_no_tap` | `shunt <ref> pad <n>: no sense tap found` |

`--compare` directions: `offset_pct`, `depth_mm`, `gap_mm`, `diff_mm`, `area_mm2` lower is better;
all others `changed`.

`--suggest` lists parts with a value above 0 and up to 0.1 ohm (`5m`, `0R005`, `0.005`, `5mR`, `5 mΩ`) and
2 or 4 pads, and parts with 4 pads and `Kelvin` or `4-terminal` in the footprint name. References
starting with C, L, D or F are left out. `sense` holds the net ties on the shunt pads. With
`--json`, `results` is a list of `name`, `shunt`, `value`, `nets`, `sense`, `toml`.

### Sense error (`--dc`)

`lohuwika layout kelvin <board> --dc` (LoHuWiKa#086) also runs the solver of the tool `dc` with the `dc` items
of the config. Examples and limits: [kelvin.md](../layout/kelvin.md#what-a-wrong-tap-costs---dc).

- **Shunt** (`[[kelvin]]`): `v_ideal_mv` = current of its `[[dc_element]]` × resistance. The element is the
  first one between two pads of the shunt, any name. `v_sense_mv` = voltage between the two taps, read in the
  grid cell under each tap. Both count from the first to the second pad of the element.
  `error_pct` = `(v_sense − v_ideal) / v_ideal · 100`.
- **Voltage tap** (`[[sense]]`): `v_sense_mv` = `V(tap) − V(gnd_tap)`, `v_ideal_mv` = `V(ref) − V(gnd_ref)`,
  `error_mv` = their difference. Without the ground pads both are 0 V.
- **Pads are ideal conductors** in `dc`. A tap anywhere on the shunt pad gives 0 %.
- **Shared sense pad** (`kelvin_shared_net`): the voltage of that sense pad counts.
- **4 pads:** sense pads without copper to a sink have the voltage of the resistor, error 0.
- **No tap** (`kelvin_no_tap`): the entry is not in `results`, its finding stays.
- **Not defined:** below 1 µV `v_ideal`, `error_pct` is null, warning `shunt <ref>: no current; error not
  defined`. A pad without a voltage: `shunt <ref>: a sense pad has no copper to a dc_sink; error not defined`
  or `sense '<name>': pad <pad> has no copper to a dc_sink; error not defined`.

`results` holds shunts and voltage taps in one list, the largest error compared with its limit first:

| Key | Content |
|---|---|
| `name` | from the config |
| `kind` | `shunt` or `sense` |
| `error_pct` (shunt), `error_mv` (sense) | with sign; null when not defined |
| `v_sense_mv`, `v_ideal_mv` | as above; null without a voltage |
| `shunt`, `taps`, `pair` | only shunts, as without `--dc` |
| `ok` | true without a finding, null when the error is not defined and there is no other finding |

| Finding | Message |
|---|---|
| `kelvin_error` | `shunt <ref>: sense error <e> % (<v_sense> mV measured, <v_ideal> mV ideal)`, above `max_error_pct` |
| `sense_error` | `sense '<name>': <e> mV between tap and reference (limit <l> mV)`, above `max_error_mv` |

The findings of the geometry are in the answer too. `--compare`: the `error_pct` or `error_mv` closer to 0 is
better; the sign does not count. The baseline file is the same with and without `--dc`.

## Tool `loops`: current loops (LoHuWiKa#033)

Area, length and estimated inductance of a loop that a switched current takes, for example input
capacitor, high side and low side switch of a converter. A small loop rings and radiates less.

```sh
lohuwika layout loops board.kicad_pcb --suggest --nets VIN,SW,GND   # pads for the config
lohuwika layout loops board.kicad_pcb --save-baseline
lohuwika layout loops board.kicad_pcb --compare --sim result.csv    # after a change
```

- **`placement`:** straight lines through the pad centres in the given order. Works before routing.
- **`routed`:** shortest way along tracks, arcs and vias of the net between each pad and the next.
  Two pads of one part on different nets are joined by a straight line: the current goes through
  the part. A zone of the net is a straight way between everything it joins, on its layer; its fill
  counts, or the outline when the file has no fill. Any other pair without copper: `routed` is null, finding `loop_open`.
- **Area:** seen from above, also over several layers. A line that crosses itself: the sum of the
  parts, each positive; a part that the line runs around twice in one direction counts twice. The
  crossing can also be in a corner, in a pad or along a piece that the line takes twice. Where it only
  touches itself it does not cross, and a piece that it runs there and back counts nothing.
- **`L_nH`, `score`: estimates.** The inductance is that of a round loop with the same area,
  `L = µ0 R (ln(8 R / a) - 2)`, `a` half of the narrowest track on the way. It ignores planes below
  the loop, which make it smaller. Use it to see whether a change is better or worse, not as a value for a
  calculation. Null when the loop is smaller than its track.
- **`--sim`:** `max_di_dt` is the steepest slope of `current_signal` between two rows at least 1 ps apart.
  `score` is `L_nH * max_di_dt`, the estimated peak of the induced voltage. An ideal switch without
  rise time gives a much too large slope. A column without a slope (no row, one row, a value in it or in
  `time` that is not finite) is E0712 (LoHuWiKa#307).

`results` is a list, loops with a finding first, then the largest:

| Key | Content |
|---|---|
| `name`, `pads` | from the config |
| `placement` | `area_mm2`, `perimeter_mm`, `width_mm`, `L_nH` (2 decimals used), `estimate` (always true), `score` in V with `--sim` |
| `routed` | the same with `length_mm` instead of `perimeter_mm`, and `vias`; or null |
| `max_di_dt` | A/ns, with `--sim` and `current_signal` |

| Finding | Message |
|---|---|
| `loop_open` | `pads <a> and <b> not connected on copper` |
| `loop_area` | `loop '<name>' area <a> mm² exceeds <max> mm²`; the routed area, or the one of the placement when `routed` is null |

Warnings: `loop '<name>' uses both sides; area is the projection`,
`loop '<name>' crosses itself; check pad order` (placement), `no loop entries in config; --suggest --nets lists the pads`.

`--compare` directions: `area_mm2`, `perimeter_mm`, `length_mm`, `vias`, `L_nH`, `score` lower is better;
all others `changed`.

`--suggest --nets`: per part one line, `C1 (10u): C1.1 VIN C1.2 GND`. With `--json`, `results` is a
list of `ref`, `value`, `pads` (`pad`, `net`, `x_mm`, `y_mm`). Unknown net: E0703.

## Tool `decoupling`: capacitors at their IC (LoHuWiKa#034)

Distance of a decoupling capacitor to the supply pin of its IC, and the loop from the capacitor over
the supply pin and the ground pin back to the capacitor. Far away or with a large loop it hardly works
at high frequency.

```sh
lohuwika layout decoupling board.kicad_pcb --assign C5:U3,C6:U3 --save-config
lohuwika layout decoupling board.kicad_pcb --save-baseline
lohuwika layout decoupling board.kicad_pcb --compare     # after moving parts
```

- **Supply and ground pad of the capacitor:** as `power_pin` or `gnd_pin` say. Without them, the pad
  whose net name contains `GND` or `VSS`, or is `0`, is the ground. If that fits both or none: the
  net with more pads on the board, else the second pad.
- **Pins of the IC:** `power_pin` and `gnd_pin`, or for each capacitor pad the nearest IC pad on
  its net. The answer names them.
- **`distance_mm`:** from the centre of the supply pad to the centre of the supply pin.
- **Loop:** the same as in the tool [`loops`](#tool-loops-current-loops-lohuwika033), with a track width of 0.25 mm
  where there is no track. IC and capacitor are crossed by a straight line.
- **Rating:** `good` when distance and loop area are both within the `good` limits, `ok` when both are
  within the `ok` limits, else `bad`. The routed area counts. When a connection has no copper, the area
  of the placement counts and `rated_by` is `placement only`.
- **The default limits are assumed values**, not from a standard. Other limits in the config: `rules` is `custom`.

| Key | Content |
|---|---|
| `summary` | number of capacitors rated `good`, `ok`, `bad` |
| `worst` | the first 5 of `caps`: `name`, `rating`, `distance_mm`, `area_mm2` (the area that was rated) |
| `rules`, `limits` | `default` or `custom`; the four limits |
| `caps` | all entries, worst first (below) |

| Key in `caps` | Content |
|---|---|
| `name`, `cap`, `ic` | `<cap>:<ic>`, and both parts |
| `power_pin`, `gnd_pin` | pins of the IC that were used |
| `distance_mm` | see above |
| `placement`, `routed` | as in `loops`; `routed` null without a complete way |
| `open` | the first two pads without a way of copper, `C5.1 to U3.7`; null when routed |
| `rating`, `rated_by` | `good`, `ok`, `bad`; `routed` or `placement only` |

A capacitor without a loop is rated `bad`, its other values are null, and it has a finding `decoupling_net`:

| Message | When |
|---|---|
| `<cap> shares no net with <ic>` | no pad of the IC is on a net of the capacitor |
| `<ic> has no pin on the net of <REF.PAD>` | only one net of the capacitor is on the IC |
| `<cap> has both pads on net '<net>'` | |
| `pin <REF.PAD> is not on the net of <REF.PAD>` | `power_pin` or `gnd_pin` is on another net |

A rating of `bad` alone is no finding. Warnings: `'<name>' uses both sides; distance and area are the projection`,
`no decoupling entries in config; use --assign <CAP:IC,...>`.

`--compare` directions: `distance_mm`, `bad` and the values of the loop lower is better, `good` higher is
better; all others `changed`. An entry that is no longer among the worst 5 shows `gone` in `worst`.

**Limit:** no impedance over frequency, no self-resonance of the capacitor, no plane capacitance.

### Hot loops and reference layout (LoHuWiKa#101)

```sh
lohuwika layout decoupling board.kicad_pcb --reference
```

**Pins of a list:** `power_pins` gives one row in `caps` per pin. In a shared list, the capacitor with the
shortest distance to the pin counts; a capacitor may serve several pins.

**Hot loops**, for a buck converter with its switches in the IC. For external switches use the tool
[`loops`](#tool-loops-current-loops-lohuwika033).

- **Input loop:** input capacitor + → `vin_pin` → `gnd_pin` → input capacitor −. It carries the steep
  current edges: the most important one.
- **Output loop:** `switch_pin` → inductor → output capacitor + → − → `gnd_pin`. Only with `switch_pin`,
  `inductor` and `output_cap`. It goes around the inductor, so it is larger.
- Measured as in `loops`; IC, capacitors and inductor are crossed by a straight line.
- **Rating** by the area only, routed if there is copper all the way: `good` up to 20 mm², `ok` up to 50 mm².
  The same limits count for both loops. They are assumed values.

The keys appear only with a `[[hot_loop]]` or with `--reference`:

| Key | Content |
|---|---|
| `hot_loops` | worst first: `name` (`<entry>:input` or `<entry>:output`), `loop`, `ic`, `pads`, and `placement`, `routed`, `open`, `rating`, `rated_by` as in `caps` |
| `hot_loop_rules`, `hot_loop_limits` | `default` or `custom`; the two limits |
| `reference` | one row per role, largest deviation compared with its limit first |

**Reference layout:** the part file of the IC may say where its manufacturer places the capacitors
(`[reference_layout]`, [SPEC](../../library/SPEC.md#64-reference-layout-reference_layout)). `[[ic]]` names the part file. No
part of the library shipped with LoHuWiKa has one yet.

- **Without `--reference`:** the finding `hint_reference_layout` says that there is one.
- **With `--reference`:** every role is compared with its capacitor. The reference position follows position,
  rotation and side of the IC. Position means the origin of the footprint, for chip capacitors of KiCad the middle.
- **Capacitor of a role:** the entry with this `role`. Without one, the entry whose `power_pin` is the `pin` of the
  role; an entry without `power_pin` fits when it is on the net of that pin. Only a clear match counts.
- **Rotation** is only shown. 180 degrees are a deviation too: the pads are swapped.

| Key in `reference` | Content |
|---|---|
| `name`, `ic`, `role`, `pin`, `cap` | `<ic>:<role>`, IC, role, supply pin, capacitor |
| `x_mm`, `y_mm`, `rotation_deg` | reference position on the board; `rotation_deg` null when the part has none |
| `deviation_mm`, `deviation_deg` | distance and smallest angle to it; `deviation_deg` null without an angle or on the other side |
| `max_distance_mm` | limit of the part |
| `same_side` | whether the capacitor is on the side of the IC |

| Finding | Message |
|---|---|
| `hot_loop_net_mismatch` | `vin_pin <REF.PAD> is not on a net of <cap>`, `gnd_pin <REF.PAD> is not on a net of <cap>`, `switch_pin <REF.PAD> is not on a net of <inductor>`, `<cap> is not on the output net of <inductor>`. The loop is still measured |
| `hint_reference_layout` | `<ic>: manufacturer reference layout available (<title>, <revision>, <section>); compare with --reference` |
| `reference_deviation` | `<ic>: <cap> (role '<role>') is <d> mm from its reference position, limit <l> mm`, `<ic>: <cap> (role '<role>') is on the other side of the board than the IC` |
| `reference_role` | `<ic>: role '<role>' at pin <pin> has no capacitor in the config`, `<ic>: role '<role>' at pin <pin> fits several entries; set role or power_pin in [[decoupling]]`, `<ic>: role '<role>' of <cap> is not in the reference layout` |

With `--group`, only the roles of its capacitors are compared; roles without a capacitor are no finding.

Warnings: `'<name>' uses both sides; area is the projection`,
`'<name>' has no output loop; it needs switch_pin, inductor and output_cap`,
`--reference needs [[ic]] entries with ref and part in the config`, `<ic>: '<part>' has no [reference_layout]`.

`--compare`: the values of the hot loops and both deviations lower is better.

### Apply the reference layout: `--apply` (LoHuWiKa#102)

```sh
lohuwika layout decoupling board.kicad_pcb --reference --apply --dry-run
lohuwika layout decoupling board.kicad_pcb --reference --apply
```

Moves every capacitor of a role to its reference position and rotation. Needs KiCad 10 with this board open and
"Enable KiCad API" on. The IC never moves.

1. KiCad gives a copy of its board. It has to be the same as the file, else E1325. A file that KiCad 10 has not
   written itself also differs: save it in KiCad once.
2. Copy of the file: `<board>.bak-YYYYMMDD-HHMMSS` next to it, time in UTC. Without it nothing moves (E1326).
3. The capacitors move with the MCP tool [`pcb_move_item`](mcp.md): one undo step each, `Ctrl+Z` works.
4. KiCad saves the board. The check runs again on the new file: its answer is the output.

Nothing to move: no copy, no KiCad needed. Without an angle in the role the capacitor keeps its own.
Socket and token as in `lohuwika-mcp`: `KICAD_API_SOCKET`, `KICAD_API_TOKEN`.

| Finding | Message |
|---|---|
| `reference_apply_blocked` | `reference_apply_blocked: <ref>: <reason>`. This capacitor stays where it is |
| `reroute_needed` | `reroute_needed: <ref>`: a track or a via ends at a pad of the moved capacitor. Tracks stay as they are |

Reasons: `courtyard collision with <ref>`, `outside the board outline`, `on the other side of the board than the IC`,
`the footprint is locked`, `the footprint has no UUID`, `it is the capacitor of <ic>:<role> too`.

- **Collision:** the box of the courtyard in the footprint, turned with it; without a courtyard the box of the pads.
  Counted where all capacitors are at the end. Two that want the same place: the first one of the board file gets it.
- **Outline:** courtyard inside the outline, no cutout in it. A board without an outline is not checked.

The last line of the text is `apply: <n> moved, <k> blocked, <d> deviations left`, with `--dry-run`
`apply: <n> to move, <k> blocked, nothing changed (--dry-run)`. In JSON `results.apply`:

| Key | Content |
|---|---|
| `dry_run` | `true`: nothing was moved |
| `moves` | `name` (`<ic>:<role>`), `cap`, `from` and `to`, each with `x_mm`, `y_mm`, `rotation_deg` |
| `blocked`, `deviations_left` | number of capacitors that stayed; number of `reference_deviation` findings |

## Tool `thermal`: temperature over time (LoHuWiKa#037)

```text
lohuwika layout thermal board.kicad_pcb --t-end 300 --csv heat.csv --view heat.html
lohuwika layout thermal board.kicad_pcb --steady
```

Heat from the current in the copper (`[[dc_source]]`, `[[dc_sink]]`, `[[dc_element]]` as in [`dc`](#tool-dc-dc-current-in-the-copper-lohuwika036))
and from parts spreads over the board. Hot copper has more resistance, so the current moves to cooler
copper; every time step repeats both until they fit. Without `[[dc_source]]` only the parts give heat.

```toml
[thermal]                       # optional, all keys too
k_copper = 390.0                # W/(m·K)
k_fr4_in_plane = 0.8            # W/(m·K), along the board
k_fr4_through = 0.3             # W/(m·K), through the board; above 0
cv_copper = 3.45e6              # heat capacity, J/(m³·K)
cv_fr4 = 2.0e6                  # J/(m³·K)
tempco = 0.00393                # copper resistance, 1/K at 20 °C; 0: the current does not move
h = 10.0                        # convection on both sides, W/(m²·K)
emissivity = 0.9                # radiation on both sides, 0 to 1
ambient_c = 25.0                # °C
start_c = 25.0                  # °C at t = 0; default: ambient
dt = 0.1                        # time step, s
save_every = 10.0               # s between two saved states (JSON, viewer); default: a tenth of the run
png_range_c = [25.0, 80.0]      # colour scale of the images; default: lowest to highest of each image

[[heat_source]]                 # loss of a part, spread over its area
ref = "U1"
power_w = 1.5

[[fixed_temperature]]           # heat sink or screw
name = "screw"
pad = "H1.1"                    # or layer = "B.Cu" with from = [x, y] and to = [x, y]
temperature_c = 40.0            # default: ambient
```

The material values are assumptions for usual FR4. The grid and `max_iterations` come from `[dc]`; `temperature_c`
there is not used. An unknown part, pad or layer is E0703.

### Model

- One temperature per grid cell and copper layer, on the same grid as `dc`. FR4 is shared between the layers:
  half of each gap belongs to the layer above it, half to the one below.
- Conduction along the layers in copper and FR4, between the layers through FR4 and the barrels of the vias.
- The front and the back give heat to the air: `h · (T − Ta) + emissivity · σ · (T⁴ − Ta⁴)`, in kelvin. Inner
  layers and the edges of the board do not. Air flow and other boards near by are not in the model.
- Cells outside of the board outline and in its cutouts are no board. When the outline is not closed the whole
  grid counts, with a warning.
- The area of a part is the box around its pads, on its side of the board. The loss of a `[[dc_element]]` goes
  half into each of its two pads.
- Time steps are implicit (backward Euler), so a long `dt` is stable but less exact: the error falls in
  proportion to `dt`. Compare with half the step when the start of a curve matters.
- The rounds of current and temperature end when no cell changes by 0.01 K or more; 50 rounds at most (E0910).

Limits (E0901, E0903): 5 million cells, 10 million time steps, 10 000 images, 50 million temperatures in the viewer.

### Results

`--csv <file>`: the state at t = 0 and after every step; with `--steady` a last row with `t_s` = `inf`. The file grows
while the run goes on and always ends with a complete row.

| Column | Meaning |
|---|---|
| `t_s` | time |
| `max_c`, `max_layer`, `max_x_mm`, `max_y_mm` | highest temperature and its cell |
| `electrical_j`, `parts_j` | energy of this step from the ports and from `[[heat_source]]` |
| `joule_j` | loss in the copper alone |
| `stored_j`, `convection_j`, `radiation_j`, `fixed_j` | energy that the board stores, and that leaves it to the air and to fixed places |
| `energy_error` | part of the input that is missing: \|in − stored − out\| / in |
| `I(<name>)` | current of a port or `[[dc_element]]`, A |
| `T(<REF.PAD>)`, `T(<REF>)` | mean temperature of a pad (copper cells of all layers) and of the area of a part, °C |

The table can be the ambient temperature of a [fuse](../parts/fuses.md#ambient-temperature) (LoHuWiKa#038):
`.stim XF1 t_ambient pwl file=heat.csv col=T(F1)`. A pad number with a comma needs quotes: `col="T(U1.1,2)"`.

In the row `inf` the energies are those of one second. The input comes from the voltages and currents of the ports
and from the config, stored and leaving energy from the temperatures: the balance is a check, not a
result of the solver. It stays below 10⁻⁶.

JSON `results`: `grid`, `ambient_c`, `dt_s`, `steps`, `coupling_rounds` (most of a step), `times` (saved states with
`t_s`, `max_c`, `layer`, `x_mm`, `y_mm`; `t_s` null: steady state), `max_c` and `max_at` (highest of the whole run),
`pads` and `parts` at the end (hottest first), `currents` (`current_a` at the end, `start_current_a`), `energy` (sum of the
run in mJ, `error_ppb` the largest of a step), `steady_power` (mW), `images`. `--compare`: temperatures and
`error_ppb` lower is better.

`--png-every <s> --png-dir <dir>`: `thermal_0000.png` for t = 0, then one image each time; all copper layers one below
the other, blue is cold, red is hot, grey is no board.

`--view <file>`: the [viewer of `field`](#tool-field-current-flow-on-the-board-lohuwika046) with the temperature as colour
(switch `temperature`) and a slider over the saved states. A click shows T of the point and of the part there.
Arrows and voltages are those of the end. The file needs about 5 bytes more per cell and saved state. Scripted
checks: `#test=time:<index>;click:...`.

## Scenario: fuses in parallel (LoHuWiKa#039)

```text
lohuwika layout scenario examples/fuse-cascade/edge.toml [--out <dir>]
```

A constant current enters the board at one pad and goes through parallel fuses to the `[[dc_sink]]` of the layout
config, until all fuses blew or the time is over. Example with three scenarios:
[examples/fuse-cascade](../../examples/fuse-cascade/README.md).

```toml
title = "300 A through 10 fuses"  # optional
board = "edge.kicad_pcb"        # paths start at the folder of this file
config = "lohuwika-layout.toml" # [dc], [thermal], [[dc_sink]]; no [[dc_source]], no [[dc_element]]
t_end = 600.0                   # s

[source]
pad = "J1.1"
current_a = 300.0
contact_ohm = 50e-6             # optional, default 0: its loss heats the part of the pad

[fuses]
part = "../../library/parts/protection/generic_fuse_blade_regular.toml"
rating_a = 25
refs = ["F1", "F2"]             # each between its pads 1 and 2
ambient_from_board = true       # default. false: air (`ambient_c`) around the elements

[expect]                        # optional: what makes the scenario pass
blown = "all"                   # or "none"
first = "F1"
order_by_distance = true        # from [source] pad to the middle of the fuse; from the 3rd blow on direct neighbours may swap
equal_within = 0.01             # each current against their mean, while all fuses are intact
```

**Model.** Current and heat as in [`thermal`](#tool-thermal-temperature-over-time-lohuwika037), solved together with one
temperature per fuse element: `c_th·dT/dt = I²·R(T) − (T − T_pads)/r_th`, `R(T) = r_cold·(1 + tempco·(T − 25 °C))`, the
same equations as the [fuse part](../parts/fuses.md). `T_pads` is the mean of its two pads. The electrical loss of a fuse
goes half into each pad. An element at `t_melt` opens for ever (10⁹ Ω), at t = 0 too when it starts at
or above it; after the last blow the run ends.

**Time steps.** At most `dt` of `[thermal]`, at most 10 K more in an element, and shorter so that a step ends when an
element melts (0 to 0.5 K above `t_melt`). In `edge` the first blow moves by 0.8 % with steps of 0.02 s and by 1.4 %
with a grid of 1 mm. Fuses that melt in the same step get the same time, ordered by distance.

**Report.** Folder `<name>-report` next to the scenario file, or `--out`:

| File | Content |
|---|---|
| `report.md` | input, checks, blown fuses, temperatures over time, and for every fuse value whether it comes from a datasheet or is **assumed** |
| `currents.svg`, `cascade.svg` | current of every fuse; all the time, and from the first blow on |
| `blow_<NN>_<ref>.png`, `end.png` | temperature map at every blow and at the end, one colour scale |
| `log.csv` | every step: `t_s`, `max_c`, `energy_error`, `I(<ref>)`, `T_element(<ref>)` (empty when blown), `T_pads(<ref>)`; after a blow a second row with the same time and the new currents, as long as a fuse is left |

**Checks.** Always: sum of the fuse currents equals the source within 0.1 %, a blown fuse carries less than 10⁻⁶ A, energy
balance of every step within 10⁻⁶. Then `[expect]`. Exit code 0: all passed; 3: one failed.

**Errors.** Unreadable or wrong file E0705, unknown key E0702, unknown pad E0703, source or element in the config and a part that is no
fuse E0903, rating E0920 and E0922. A board above 1000 °C is E0911: the report is written, says so and has the states before.

## Tool `stray`: stray field of inductors (LoHuWiKa#110)

Estimates the voltage that the field of the inductors induces in sensitive tracks, and names bad spots.
Kinds of inductors: [inductors.md](../parts/inductors.md).

```sh
lohuwika layout stray board.kicad_pcb --save-baseline
lohuwika layout stray board.kicad_pcb --compare                  # other part or other place
lohuwika layout stray board.kicad_pcb --victims FB,/SENSE --sim result.csv
```

- **Victims:** all tracks of the nets of `--victims`. Without it: the nets of `[[sensitive]]` and of the
  pads `sense` and `meas` of `[[kelvin]]`. No net at all: line `stray: no victim nets configured`, exit 0; the
  rules that need no victim still run.
- **Inductors:** the parts of `[[inductor]]`. A part named `L` and a number without an entry, or an entry whose
  part has no `[inductor]`, gives the finding `no_construction_data`. With `--group` only the inductors of the group.

| Key | Content |
|---|---|
| `max_induced_uv` | largest voltage of a track in µV; null without a voltage |
| `victim_nets`, `victim_segments` | the nets; number of tracks with a voltage |
| `inductors` | `ref`, `construction`, `di_dt_a_us` (steepest current, A/µs), `max_induced_uv` (its part alone) |
| `victims` | the 10 worst tracks, largest voltage first: `name` (`<net> <layer> (<x>, <y>)`), `net`, `layer`, `x_mm`, `y_mm` (middle), `length_mm`, `induced_uv`, `inductor` (the one with the largest part), `plane` (its effect for that inductor: `none`, `below`, `between`) |

| Finding | Message |
|---|---|
| `no_construction_data` | `no_construction_data: <ref>` |
| `no_stray_data` | `no_stray_data: <ref>: the part has no stray_dipole; no induced voltage` |
| `gap_too_close` | `gap_too_close: <ref>: <copper> at (<x>, <y>) is <d> mm from the air gap, limit <l> mm (<n> x <gap> mm)`; per net the nearest copper. Tracks, vias, pads of other parts and zones count, the nets of the inductor itself do not: they must reach it |
| `outer_gap` | `outer_gap: <ref>: air gap in the outer leg, <copper> at (<x>, <y>) is <d> mm away, limit <l> mm`; per victim net |
| `toroid_return_outside` | `toroid_return_outside: <ref>: the return wire of the winding runs outside; the winding acts as one open turn` |
| `spiral_no_ground` | `spiral_no_ground: <ref>: no plane under the spiral` or `the plane on <layer> has an opening of <d> mm under the spiral` |

Warnings: `<ref>: no ripple_a and f_hz, and no current_signal with --sim; no induced voltage`,
`<ref>: track '<net>' runs under the part; its voltage is only a rough value`,
`<ref>: the part has an air gap but no <key>; the field of the gap is left out` (`gap_position`, `gap_width_mm` or
`l_vs_current`; several with ` and no `; a gap of 0 is no gap, LoHuWiKa#307),
`<ref>: no pads and no body_mm; skipped`, `zone without fill: its outline counts as copper`.

`--compare` directions: `max_induced_uv`, `induced_uv` lower is better; all others `changed`.

### Model

The peak voltage of a track is `|dI/dt| · |∫ A dl|` with the vector potential `A` of the inductor for 1 A.
`dI/dt` is `π · f_hz · ripple_a` (sine), or the steepest slope of `current_signal` (E0712 without one, as in `loops`). Several inductors: the sum of
the amounts, as if all peaks came together. Assumptions:

| Part | Model |
|---|---|
| Core types | A point dipole `stray_dipole` in the middle of the body, axis `stray_axis` (default `z`). `stray_dipole` is taken without the field of the air gap and, for a toroid, without the return wire |
| Toroid, `winding_return = "top"` | The winding is one turn around the ring at half height. The return runs back on top of the ring: a second, opposite dipole half of the body higher. `outside` or no value: nothing is cancelled |
| Toroid with `winding_return_radius` | Two round turns at half height: the winding around the ring with the area `stray_dipole`, and the return wire with the opposite current at its own radius. `winding_return` (`top`, `outside`) then only names the place (LoHuWiKa#290) |
| Air gap (`gap_position`, `gap_width_mm`, `l_vs_current`) | Magnetic circuit with a centre leg and a return over the outer legs. The turns follow from the inductance at 0 A. The core halves have the magnetic voltage that drops in the return path: nearly all ampere turns for `outer_leg`, only the part of the ferrite for `center_leg`. Outside this is a current around the body at half height. Assumed: relative permeability 2000, centre leg 20 % of the body area, field doubled by the ferrite surface |
| PCB spiral | Its turns as rings from the geometry. `stray_dipole` and `ground_plane_distance` of the part are not used: the geometry and the board say it |
| Plane | An ideal conductor: the image of the source below the plane. Only when one layer has copper under the whole part and along the track, without an opening longer than 3 mm (assumed). A track behind the plane (`between`) gets 0 |
| Layers | evenly spaced over the board thickness, as in `dc`; 1.6 mm without a thickness above 0 |

Only the track itself counts, not its return way: the return is taken as far away, or as lying on the plane.

**Compared with the notes of LoHuWiKa#109**, parts of `library/parts`, track 20 mm long and 5 mm from the body:

| Ratio | Notes | Model | Within factor 2 (spiral: 5 points) |
|---|---|---|---|
| gap in the outer leg against centre leg | 24 | 27 | yes |
| spiral, reduction by a plane 1.6 mm below | 93 % | 92 % | yes |

For the toroid the parts of `library/parts` are not those of the notes: there the ratio of the drum to the toroid is 28 (return on
top) and 5 (outside), and outside against top is 5. With the parts and the geometry of the source
([1](https://nearfieldnotes.com/notes/inductor-types-2/), [2](https://nearfieldnotes.com/notes/inductor-types/), a simulation, no
measurement; LoHuWiKa#290) the ratios hold:

| Ratio | Source | Model | Allowed |
|---|---|---|---|
| unshielded drum against toroid without a return wire | 79.5 | 64 | 40 to 160 |
| toroid, return outside (2.46 mm) against on top (1.68 mm) | 24 | 14 | more than 10 |

Geometry: drum 4.5 x 4.0 x 3.2 mm, toroid 7.8 x 5.2 x 1.8 mm with its long side along the track, track 10 mm long and 1 mm from the
body, plane 0.2 mm below the track. The winding goes once around the ring at 1.76 mm. The dipole of the drum is that of the library
drum. The source does not say how high the return wire lies: half height is an assumption. With the wire on top 0.9 mm higher and
the short side to the track the ratio outside against top is 6.

**Limits:** use it to compare two versions, not as an absolute value. No saturation, no field of the
tracks and vias of the converter, no shielding by other parts, no losses in the plane. Close to a part the real
field differs from a dipole.

## Tool `coil`: inductance of copper (LoHuWiKa#178)

Inductance and DC resistance of a coil, a loop or a straight piece, from its tracks and zones. For the use in a
simulation: [pcb-coils.md](pcb-coils.md).

```sh
lohuwika layout coil board.kicad_pcb
lohuwika layout coil board.kicad_pcb --json --config coils.toml
lohuwika layout coil board.kicad_pcb --netlist coils.lib
```

| Key | Content |
|---|---|
| `coils` | one object per `[[coil]]`, in the order of the config |
| `name` | its name |
| `inductance_nh` | partial inductance from `from` to `to` |
| `resistance_mohm` | DC resistance with the vias, at `temperature_c`; the value of the tool `dc` |
| `track_length_mm`, `zone_area_mm2` | tracks and zone fills that carry current, whole pieces, also below the ends |
| `vias` | vias that carry current |
| `layers` | copper layers with current |
| `pieces` | copper cells of its net |
| `grid_mm`, `temperature_c` | the settings used |

No `[[coil]]` in the config: warning `no [[coil]] in the config`, exit 0. `--compare`: all values `changed`,
because no direction is better.

**The ends** are ideal conductors, as in `dc`: the coil begins at the edge of the pad or area. Its value is that of the copper
between them. The way outside of the board (wires, return) is not in it.

**Warnings:**

- `coil '<name>': copper of net '<net>' overlaps on <layer>; real inductance is lower`: a zone of another net lies over or
  under the coil. Alternating current in the coil drives eddy currents there. The value does not contain them.
- `coil '<name>': <n> % of the tracks run at an angle with fewer than 10 grid cells in their width; the resistance is too high; lower grid_mm`
- Those of `dc`, for example `<n> zones are not filled; their outline is used (fill zones in KiCad)`.

### Netlist file (`--netlist`)

One `.subckt <name> p n` per coil with a resistor and an inductor; `p` is the end `from`. Use it with
`.include` and `X1 a b <name>`, also in another SPICE program.

### Model

1. **Current:** the solver of [`dc`](#tool-dc-dc-current-in-the-copper-lohuwika036) spreads 1 A over the copper of the net
   on a grid of `grid_mm`. So a zone and a track with the same copper have the same value.
2. **Energy:** every cell face with current is a flat bar as thick as the layer. The sum of `I_i I_k M_ik` over all pairs is
   twice the magnetic energy, so `L = 2 W / I²`. `M_ik` is the exact mean distance integral of two such bars
   (Hoer and Love), or its series from 10 cells on. The directions count: a way back lowers the value. Via barrels are thin
   vertical lines (Grover).
3. Inside of pads and via lands between the ends the current takes the shortest spread way.

**Accuracy**, 35 µm copper, against references that do not use this code (the last row: other equations, same formulas
for the partial inductances):

| Copper | Reference | Difference |
|---|---|---|
| straight, 99 x 1 mm, track or zone | formula of Ruehli and Grover, 113.97 nH | below 0.1 % |
| the same, resistance | `l / (sigma w t)` | below 0.1 % |
| square spiral, 14 turns, 9.5 to 30 mm | modified Wheeler, 4.69 µH | 1 % |
| arc of 300 degrees, radius 15 mm, width 1 mm | Neumann sum over 8 filaments | below 2 % |
| two bars back and forth, side by side or over a via | formulas of Grover | below 5 % (the ends are not in the formula) |
| U of 28 mm, on one layer and over a via | reactance of the tool `hf` at 1 kHz, both without the half cells at the ends | below 0.1 % |

**Difference to [`hf`](#tool-hf-high-frequency-current-peec-lohuwika049):** both use the same formulas for the partial
inductances. `hf` solves `R + jωL` for each frequency, so it also shows how the current moves at high frequency, but with
few cells. `coil` takes the current of `dc` and many more cells. Two differences at the ends and vias: `hf` counts the first
and last bar from the centre of a cell inside of the end (half a cell more at each end), and it takes pads and via lands as
ideal conductors, `coil` gives the current in them a way. Up to 3 % for a U of 28 mm on a grid of 0.5 mm.

**Grid:**

- The width of a track is a whole number of cells, as in `dc`. Choose `grid_mm` so that width and gap are multiples of it, with
  at least 4 cells. Otherwise the resistance is off by up to one cell of the width (0.3 mm on 0.08 mm: -7 %) and
  the inductance by about 1.5 %.
- **Tracks at an angle and arcs** have steps on the grid: the resistance is too high. Tracks of 0.3 mm:

  | Cells in the width | Resistance | Inductance |
  |---|---|---|
  | 4 | up to +41 % | up to +5 % |
  | 6 | up to +13 % | up to +1.5 % |
  | 10 | up to +8 % | up to +1 % |

  Below 10 cells the tool warns when more than 5 % of the track length is affected.
- When the grid closes a gap between two turns, the call stops with E1486. The tool `dc` does not check this.

**Limits:**

- Direct current. No skin effect and no proximity effect: the resistance rises and the inductance falls a
  little with the frequency. At 35 µm the skin depth is as large as the copper is thick at about 3.5 MHz; at the edges
  of wide tracks the effect begins earlier.
- No capacitance between the windings, so no self-resonance.
- No eddy currents in other copper, no ferrite cores, no coupling between coils in this tool; in a simulation:
  [`coupling=on`](pcb-coils.md#coupling-of-the-coils-coupling).
- Layers are evenly spaced over the board thickness, as in `dc`; 1.6 mm without a thickness above 0.
- One net per coil. Net ties and coils of pad copper alone are not supported.
- At most 150 000 copper cells (E1484) and 4 million grid cells around the coil (E0901). One coil with
  45 000 cells takes 2.6 s, one with 148 000 cells 18 s and 114 MB (median of 5 runs, one core of a busy machine). A simulation
  computes each coil in use once per call.
