# Project file: devices, stimuli, sweep, tolerance (`<project>.lohuwika.toml`)

The project file sits next to the KiCad project. It holds what the board does not have: devices on its
connectors (battery, fan, LED strip, ...), their stimuli, a sweep or tolerance setup, and the tests.
KiCad files are only read, never written. Ticket: LoHuWiKa#335 (rest of INT-09). LoHuWiKa owns this
format (Henry, 2026-12-14); lohuwika-studio writes it with its device and stimulus editor (studio#020).

```toml
format_version = "1.0"
netlist = "board.cir"
kicad_netlist = "fan-board.net"

[[devices]]
name = "fan"
part = "generic_fan_4pin"
nodes = { gnd = "J2.1", v12 = "J2.2", tach = "J2.3", pwm = "J2.4" }

[[devices]]
name = "strip"
part = "generic_led_strip"
nodes = { vplus = "J3.1", gnd = "net:0" }
params = { length = "2 m" }
stimulus = { dim = "steps 0:1 1.5:0.5" }

[[tests]]
name = "fan runs"
run = { analysis = "tran", stop = "2 s" }
expect = [
  { probe = "fan.speed", at = "2 s", min = "1500 rpm" },
  { limit_violations = 0 },
]
```

```text
$ lohuwika check-project fan-board.lohuwika.toml --library library
check-project: ok
$ lohuwika test fan-board.lohuwika.toml --library library
PASS fan runs (456 ms)
1 passed, 0 failed, 0 errors
```

Full example: [examples/fan-board](../../examples/fan-board/README.md).

## Format version

`format_version = "1.0"`, optional. This program reads format **1.0**; `lohuwika check-project --json`
names it in `project_format`. Another version is E1502.

- MINOR rises when keys are added. MAJOR rises when a key changes its meaning or goes away.
- Keys of 1.0 are stable: later versions may add keys and codes, never change or reuse them.
- Unknown keys are errors (E1500, E1440 in `[[tests]]`), so a file written for a newer LoHuWiKa fails
  loud.

## Top-level keys

| Key | Value | Read by |
|---|---|---|
| `format_version` | `"1.0"` | all |
| `netlist` | netlist file, relative to the project file | `run`, `test`, `report`, `check-project` |
| `kicad_netlist` | KiCad netlist export, relative to the project file: the [connector pins](#connector-pins) | `run`, `test`, `check-project` |
| `[[devices]]` | [devices](#devices) | `run`, `test`, `check-project` |
| `[[sweep]]` | [sweep](#sweep) | `run`, `check-project` |
| `[tolerance]` | [tolerance](#tolerance-and-monte-carlo) | `run`, `check-project` |
| `[[tests]]` | [tests](test.md#tests-keys) | `test`, `check-project` |
| `[report]` | [report.md](report.md) | `report` |
| `[simulation]` | [cache.md](cache.md), `threads`, `max_ram`; read from `<netlist stem>.lohuwika.toml` | `run` |
| `[[comm_tolerance]]` | [comm-tolerance.md](comm-tolerance.md) | `run`, `test`, `comm check` |
| `[kicad.parts]` | models of KiCad symbols, [import-kicad.md](import-kicad.md#project-file) | `import kicad` |

`[[instances]]` (the old name of [SPEC section 17](../../library/SPEC.md#17-using-a-part-in-a-circuit))
is E1500 with the hint `devices are [[devices]] tables`.

## Devices

```toml
[[devices]]
name = "battery"
part = "generic_battery_li_lfp"
nodes = { p = "J1.1", n = "J1.2" }
params = { cells_series = 4, soc_init = 0.9 }
features = { protection = true }
stimulus = { cell_temp = "constant 40" }
```

| Key | Value |
|---|---|
| `name` | letters, digits and `_`, starting with a letter or `_`; unique in the file (not case sensitive). The instance is `X<name>` |
| `part` | part id of the library (`--library <dir>`, [library.md](library.md)) |
| `nodes` | table pin -> node, every pin of the part, no other key. A node is `"<ref>.<pin>"` (connector pin) or `"net:<name>"` (net of the netlist, `net:0` is ground) |
| `params` | table parameter -> value, [SPEC section 5.1](../../library/SPEC.md#51-value-forms): TOML number, quantity string in the unit of the parameter (`"2 m"`, `"25 mOhm"`), or `"{expression}"` of `.param` values. `boolean`: `true`, `false`; `enum`: one of its words |
| `features` | table feature -> `true` (`+feature`) or `false` (`-feature`) |
| `stimulus` | table drive -> `"<mode> <arguments>"`, the modes and arguments of `.stim` ([library.md](library.md#driving-quantities)): `constant`, `steps`, `ramp`, `pwl`, `sine`, `profile`, `random`. File paths are relative to the project file |

- `name` must differ from every element and instance of the netlist, as `<name>` and as `X<name>` (E1506).
- A `net:` node must be a node of the netlist, or `0` or `gnd` (E1508). A net that only a device uses
  would float.
- The netlist must not have a `.stim` line for a drive of a device (E0272).
- Devices need a part library: `--library <dir>` on the command line (E1516).

### Connector pins

`"J1.1"` is the net on pin `1` of the part `J1` in the KiCad netlist export of `kicad_netlist`
(`kicad-cli sch export netlist --format kicadsexpr`, or Eeschema, File, Export, Netlist, KiCad):

- `<ref>`: the reference as in KiCad (case sensitive); `<pin>`: the pin number.
- Net of the pin: its KiCad name without a leading `/` (nets of the root sheet), lower case, as every
  netlist name. `/VBAT` is `vbat`, `GND` is `gnd` (ground).
- That name must be a node of the netlist (E1513). A pin on no net of KiCad (`unconnected-...`) is no
  node.
- The export is read only when a connector pin is used. Without `kicad_netlist`: E1509.

### Netlist lines

`lohuwika run` and `lohuwika test` add the devices to the netlist as these lines, after the last line
before `.end`. The result is that of the netlist with the same lines written by hand, bit for bit.

```spice
.param <device>_<param>=<first value>                 (lohuwika run, one per swept device parameter)
X<name> <node of each pin, in pin order> <part> <param>=<value>... [<param>={<device>_<param>}]... [+f|-f]...
.stim X<name> <drive> <mode> <arguments>
.step ...                                             (lohuwika run, one per [[sweep]] entry)
.tol ...                                              (lohuwika run, one per [tolerance] item)
```

- Order: `.param` lines, cards in device order, `.stim` lines in device and key order, `.step`, `.tol`.
- Parameters in key order; swept parameters after the others, as `{<device>_<param>}`; features last.
- Values: a TOML integer as its digits, a TOML float as the shortest text with the same bits (`0.1`,
  `1e-7`), a quantity string as its number with the SPICE suffix of its prefix and without its unit
  (`"10 uF"` is `10u`, `"2 MOhm"` is `2meg`, `"5 m"` is `5`), an expression as written.
- Error messages of these lines name the project file and the line of the key; `.stim` files are read
  relative to the project file.
- Result columns: `v(x<name>.<node>)`, `i(x<name>.<element>)`, `s(x<name>.<signal>)` ([library.md](library.md)).

## Sweep

One to three `[[sweep]]` entries, each one `.step` line ([step.md](step.md)); `lohuwika run <project>`
runs all combinations.

```toml
[[sweep]]
param = "strip.length"
values = ["1 m", "2 m", "5 m"]

[[sweep]]
param = "rload"                # .param rload=... of the netlist
start = 10
stop = 100
step = 10
```

| Key | Value |
|---|---|
| `param` | `"<device>.<parameter>"` (a `real` or `integer` parameter) or the name of a global `.param` of the netlist |
| `values` | list of values: `.step param <p> list ...` |
| `start`, `stop`, `step` | `.step param <p> <start> <stop> <step>` |
| `start`, `stop`, `per_decade` | `.step dec param <p> <start> <stop> <n>` |
| `start`, `stop`, `per_octave` | `.step oct param <p> <start> <stop> <n>` |

- Exactly one of `values`, `step`, `per_decade`, `per_octave`.
- Values of a device parameter are in its unit, as `params`; values of a global parameter are numbers or
  quantity strings (the unit is not checked).
- A device parameter is stepped through the global parameter `<device>_<param>` (lower case), its
  `.param` line has the first value. The netlist must not have a `.param` of that name (E1537).
- The CSV and the rules are those of `.step`: column `<device>_<param>`, at most 10 000 runs (E1050).
  A `.step` line of the netlist counts too: at most 3 lines together, no parameter twice (E1053).

## Tolerance and Monte Carlo

`[tolerance]` stores what `.tol` lines and `--mc <n> --seed <s>` or `--wc` give
([tolerance.md](tolerance.md)).

```toml
[tolerance]
n = 100
seed = 1
items = [
  { type = "r", percent = 1 },
  { element = "C1", percent = 20, dist = "gauss" },
  { param = "strip.length", percent = 10 },
]
```

| Key | Value |
|---|---|
| `n` | Monte Carlo runs, 1 to 100000 (`--mc <n>`) |
| `seed` | whole number from 0 (`--seed <s>`); needs `n` |
| `wc` | `true`: worst case (`--wc`); not with `n` or `seed` |
| `items[]` | each `.tol <target> <percent> [dist=<d>]` |
| `items[].element` | an R, C or L of the netlist by name |
| `items[].type` | `r`, `c` or `l` |
| `items[].param` | `"<device>.<parameter>"`: `.tol X<device>.<parameter> <percent>`, a `real`, adjustable parameter (LoHuWiKa#336, [tolerance.md](tolerance.md#part-parameters)); a `.param` of the netlist is E1545 |
| `items[].percent` | number or `"<x> %"`, 0 or more, below 100 |
| `items[].dist` | `uniform` (default) or `gauss` |

- Exactly one of `element`, `type`, `param` per item. Without items the defaults of `.tol` apply.
- `[tolerance]` needs `n` or `wc = true` (E1544).
- The command line wins over the file: `--mc` over `n`, `--seed` over `seed`, `--wc` over both. `--mc`
  alone keeps `seed` of the file.
- `lohuwika run` refuses a file with `[[sweep]]` and `[tolerance]` (E1547), as `--mc` with `.step`.
- A device parameter: the `.tol` line checks type, value and range (E1065 to E1069 of
  [tolerance.md](tolerance.md#errors)); `check-project` gives these with the key of the item, `run` in the
  format of `lohuwika run`. Its CSV column is `x<device>.<parameter>`. A parameter in `[[sweep]]` and
  `[tolerance]` is E1535.

## Commands

### `lohuwika run <project>`

```text
lohuwika run <project>.lohuwika.toml [options of run]
```

Runs the netlist of the project with the [netlist lines](#netlist-lines) of devices, sweep and
tolerance. All options of `run` apply ([transient.md](transient.md)); devices need `--library`. A
problem of the project file: every problem on standard error, exit 1, nothing runs.

### `lohuwika test <project>`

As [test.md](test.md), with the devices and their stimuli. A test can set stimuli of its own and probe
devices ([test.md](test.md#tests-keys)). The tests run once with nominal values: with `[[sweep]]` or
`[tolerance]` one line on standard error, the exit code does not change:

```text
notice: lohuwika test runs every test once with nominal values and does not use [[sweep]] and [tolerance] of <file>
```

### `lohuwika check-project`

```text
lohuwika check-project <project> [--library <dir>]... [--json]
```

Reads the project file, the netlist, the KiCad netlist export, the stimulus files and the library, and
runs every check of `run` and `test` on them: all keys of this page and of `[[tests]]` (E1440), the
netlist lines with the part library (E02xx), every probe of every test (E1442, E1525). Nothing is
simulated, no file is written. Every problem is reported, not only the first.

- `<project>`: as for `lohuwika test`.
- Text: one line per problem on standard output, `<file>:<line>: error <code>: <key>: <message>`, then
  `check-project: ok`, `check-project: 1 error` or `check-project: <n> errors`.
- Paths in messages, on every system: the project file as given on the command line (`<file>`,
  `project`, `file`). A stimulus file (`pwl file=`) is joined to the folder of the project file and
  shown with `/` as separator, as in netlists.
- `--json`: one JSON object on standard output instead:

```json
{"project_check_version": "1.0", "project_format": "1.0", "project": "fan-board.lohuwika.toml",
 "errors": [{"code": "E1512", "message": "connector 'J1' has no pin '7' (pins: 1, 2)",
             "file": "fan-board.lohuwika.toml", "line": 8, "key": "devices[0].nodes.p"}]}
```

| Field | Meaning |
|---|---|
| `project_check_version` | `"1.0"`. MAJOR changes when a field changes meaning or goes away; MINOR adds fields |
| `project_format` | format version of the project file this program reads |
| `project` | the project file |
| `errors[]` | in the order found; `[]` when clean |
| `code`, `message` | code and text without the place |
| `file`, `line` | place; `""` and `0` when the problem has none |
| `key` | key path in the project file, list indices from 0 (`devices[0].nodes.p`, `tests[1].expect[0].probe`); `""` when none |

Exit code: 0 clean, 1 with problems, 2 invalid command line.

## Errors

Codes of the project file. Text: `<file>:<line>: error <code>: <key>: <message>`.

| Code | Message | Cause | Fix |
|---|---|---|---|
| E1500 | `unknown key '<k>'` (also `in a device`, `in a sweep entry`, `in [tolerance]`, `in a tolerance item`); `unknown key 'instances'; devices are [[devices]] tables (docs/api/project.md)` | key not in format 1.0 | remove it, or use the name of this page |
| E1501 | `<key> must be a string, found <type>`, `<what> must be a table`, `devices must be [[devices]] tables`, `feature '<f>' must be true or false`, `stimulus must be a string with a .stim mode, ...`, `values must be a list with at least one value`, `<kind> must be a whole number from 1 to 1000000`, `seed must be ...`, `percent must be a number`, ... | value of the wrong type | write the type of the table above |
| E1502 | `format_version '<v>' must be "<MAJOR>.<MINOR>", like "1.0"`; `format_version '<v>' is not supported; this LoHuWiKa reads 1.0` | other format version | update LoHuWiKa, or write `1.0` |
| E1503 | `device needs name` (`part`, `nodes`); `sweep entry needs param`; `tolerance item needs percent` | key missing | add it |
| E1504 | `device name '<n>' must be letters, digits and _, starting with a letter` | name is no netlist name | rename |
| E1505 | `device name '<n>' given twice, first in line <l>` | two devices, one name (not case sensitive) | rename one |
| E1506 | `device name '<n>' clashes with an element of the netlist (X<n> or <n>)` | the netlist has that name | rename the device |
| E1507 | `node '<v>' must be <ref>.<pin> or net:<name>` | node of neither form | write `J1.1` or `net:vbus` |
| E1508 | `net '<n>' is not a node of the netlist` | typo, or a net nothing else uses | use a net of the netlist |
| E1509 | `connector pin '<v>' needs the key kicad_netlist` | no pin source | add `kicad_netlist`, or use `net:` |
| E1510 | `cannot read kicad_netlist '<path>': <reason>`; `invalid KiCad netlist <path>:<line>: <problem>` | file missing or not an s-expression export | export the netlist again |
| E1511 | `connector '<ref>' is not in the KiCad netlist <path>` | no part of that reference | use a reference of the schematic, export again |
| E1512 | `connector '<ref>' has no pin '<p>' (pins: <list>)` | pin number not on that part | use one of the listed pins |
| E1513 | `pin <ref>.<pin> is on the KiCad net '<net>'; '<node>' is not a node of the netlist` | netlist and schematic differ, or the pin is open in KiCad | make the netlist from the schematic again |
| E1514 | `pin '<p>' of part '<id>' is not connected; nodes needs every pin (<list>)` | pin left out | connect every pin |
| E1515 | `part '<id>' has no pin '<p>' (pins: <list>)` | pin name not in the part | use the pin names of the part |
| E1516 | `devices need a part library: give --library <dir>` | no `--library` | give the library |
| E1517 | `value '<v>' cannot be one word of a netlist card`; `stimulus must be one line without control characters`; `element '<e>' cannot be one word of a .tol line` | spaces, `=`, braces, quotes or control characters | write one word |
| E1520 | `stimulus '<k>' must be <device>.<drive>` | key of a test stimulus | write `fan.load_torque` |
| E1521 | `stimulus '<k>' of test '<t>': no device '<d>' in [[devices]]` | unknown device | use a device of the file |
| E1525 | `probe '<p>' is in <unit>; <min\|max> is in <u>` or `has no unit`, `in test '<t>'` | limit of a device probe in another unit; test status `error`, the other tests run | write the limit in the unit of the signal |
| E1530 | `[[sweep]] has <n> entries; at most 3` | more than 3 | remove entries |
| E1531 | `sweep entry needs one of values, step, per_decade, per_octave`; `sweep entry has <a> and <b>; give one`; `sweep entry with <form> needs start` (`stop`) | form unclear | give one form with its keys |
| E1532 | `'<p>': no device '<d>' in [[devices]]` | sweep or tolerance of an unknown device | use a device of the file |
| E1533 | `per_decade needs 0 < start <= stop` (`per_octave`) | logarithmic steps need positive values | change start or stop |
| E1534 | `step does not lead from start to stop` | `step` is 0 or points away from `stop` | change the sign or the value |
| E1535 | `parameter '<p>' is in [[sweep]] and [tolerance]` | both vary it | remove one |
| E1536 | `parameter '<p>' swept twice` | two entries for one parameter | remove one |
| E1537 | `the sweep of <d>.<p> needs the .param '<g>', which the netlist has already` | name clash | rename the `.param` of the netlist or the device |
| E1540 | `percent <x> must be 0 or more and below 100` | out of range | change it |
| E1541 | `dist '<d>' is unknown; uniform or gauss` | unknown distribution | `uniform` or `gauss` |
| E1542 | `n must be a whole number from 1 to 100000` | run count | change it |
| E1543 | `wc = true cannot be used with n or seed`; `seed needs n` | Monte Carlo and worst case mixed | keep one |
| E1544 | `[tolerance] needs n (Monte Carlo runs) or wc = true` | no method | add `n` or `wc = true` |
| E1545 | `tolerance of parameter '<p>' is not supported: --mc and --wc vary the R, C and L of the netlist and the parameters of devices` | `param` is a `.param` of the netlist (until LoHuWiKa#336 also every device parameter) | use `element`, `type` or a device parameter |
| E1546 | `tolerance item needs exactly one of element, type, param` | none or more than one | give one |
| E1547 | `[[sweep]] and [tolerance] cannot run together in lohuwika run; remove one` | as `--mc` with `.step` | remove one; `lohuwika test` and `check-project` accept the file |
| E1548 | `type '<t>' must be r, c or l` | other element type | `r`, `c` or `l` |

Codes of other places, with the project file and the line of the key:

| Case | Code |
|---|---|
| TOML syntax, no netlist | E1304 |
| Project file not readable | E1303 |
| Netlist not readable | E1012 `cannot read '<path>'` |
| Unknown part, broken part | E0200, E0207 |
| Unknown parameter, not adjustable, value outside, wrong value | E0201, E0050, E0202, E0210 |
| Value with an unknown unit, another unit, no quantity, not a number, not finite | E0030, E0031, E0032, E0006, E0033 |
| Unknown feature | E0203 |
| Unknown drive, mode, arguments, `.stim` in the netlist for the same drive | E0267, E0268, E0270, E0272 |
| A part library with conflicting parts (also two libraries with one part id) | E0123 |
| Stimulus file missing or broken | the codes of [measurement files](../../library/SPEC.md#19-measurement-files) |
| Global sweep parameter unknown | E1051 |
| Too many runs, too many `.step` lines with those of the netlist | E1050, E1053 |
| Unknown `.tol` element, `.tol` twice for one target | E1062, E1063 |
| Tolerance of a device parameter: not `real`, not adjustable, an expression, nominal ± percent outside `min`/`max` | E1066, E1067, E1068, E1069 ([tolerance.md](tolerance.md#errors)) |
| `[[tests]]` | E1440 to E1443 ([test.md](test.md#errors)) |

## Not yet

- Tests over the steps of a sweep or the runs of a tolerance setup.
- KiCad netlist from the schematic without an export: LoHuWiKa#242.
