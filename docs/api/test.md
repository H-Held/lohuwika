# Project tests (`lohuwika test`)

Run the `[[tests]]` of a project file from the command line and CI. Text lines
or a versioned JSON test report. Ticket: LoHuWiKa#141 (part of INT-09).
LoHuWiKa owns this spec (Henry, 2026-12-14). lohuwika-studio runs the same
command for its test runner view (studio#019).

```text
$ lohuwika test rc.lohuwika.toml
PASS settles (2 ms)
FAIL too fast: v(out) min = 0.632 V at 0.001 s (1 ms)
1 passed, 1 failed, 0 errors
```

## Command line

```text
lohuwika test <project> [--test <name>]... [--filter <text>] [--netlist <file>] [--library <dir>]... [--ratings <mode>] [--json] [-o <csv>]
```

- `<project>`: project file `<name>.lohuwika.toml`, a folder with exactly one
  project file, or a netlist with `<stem>.lohuwika.toml` next to it. Same
  resolution as `lohuwika report` ([report.md](report.md)). Old ending
  `.mspice.toml` still found.
- Netlist: key `netlist` of the project file, relative to its folder. A
  netlist given on the command line wins.
- Without `--test`: all tests, in file order, in one call.
- `--test <name>`: only this test. May repeat. Tests still run in file order.
- `--filter <text>`: only the tests whose name contains `<text>`, not case sensitive, in file
  order (LoHuWiKa#025). Not together with `--test` (exit 2). No test matches: no test runs,
  exit 0, text `no test name contains '<text>' in <file>`, JSON `"tests": []`.
- `--netlist <file>`: this netlist instead of the key `netlist` of the project file, relative to
  the current folder (LoHuWiKa#025). The project file then needs no key `netlist`. Its other
  paths stay relative to its own folder. `lohuwika-mcp` uses it for the netlist that
  `lohuwika import kicad` made in a temporary folder.
- `--library <dir>`: part library, as `lohuwika run --library` ([library.md](library.md)).
  May repeat. Without it a netlist with library parts is an error.
- `--ratings warn|strict|off`: [limits of library parts](ratings.md#limits-a-part-declares).
  Without it, or with `strict`, a violated limit fails the test. `warn`: only a line on
  standard error. `off`: no check. The ratings `vmax=` and so on are not checked.
- `--json`: JSON test report on standard output instead of text.
- `-o <csv>`, `--output <csv>`: waveform CSV of the test run, same format as
  `lohuwika run -o` ([transient.md](transient.md)). Only with exactly one
  `--test`. Written for `pass` and `fail`, not for `error`; an existing file
  stays unchanged on `error`.

Every test simulates the netlist on its own: `.tran` and `.options` of the
netlist give step size and tolerances, `run.stop` of the test replaces the
`.tran` stop time. The result is that of `lohuwika run` with this stop time in
`.tran`: the default width and period of `pulse`, the default frequency of `sin`,
random sources and the largest step follow from it, and `.tran` and the windows of
`.meas` and `.fft` must fit it. `.meas` and `.check` lines of the netlist are not
evaluated.
Warnings and simulation errors of the netlist go to standard error as in
`lohuwika run`; a [warning of the engine](transient.md#warnings) starts with the
name of the test.

## `[[tests]]` keys

```toml
netlist = "rc.cir"

[[tests]]
name = "settles"
run = { analysis = "tran", stop = "5 ms" }
expect = [
  { probe = "v(out)", over = "4 ms..5 ms", min = "0.98 V" },
  { probe = "i(V1)", at = "1 ms", min = "-0.4 mA", max = "-0.3 mA" },
]
```

| Key | Value |
|---|---|
| `name` | string, not empty, unique in the file |
| `run` | table: `analysis = "tran"` (only value) and `stop = "<time>"` (> 0 s) |
| `expect` | list of tables, at least one entry |
| `expect[].probe` | `v(<node>)` or `i(<device>)`: the CSV column names of `lohuwika run` (not case sensitive); or a [device probe](#devices-of-the-project-file) |
| `expect[].at` | `"<time>"`: value at this time |
| `expect[].over` | `"<t1>..<t2>"`: every sample in `[t1, t2]`; a bare number before `..` takes the unit of `t2` (`"0..5 s"`) |
| `expect[].min`, `expect[].max` | lower and upper limit, inclusive; at least one; unit `V` for `v()`, `A` for `i()`, the unit of the signal for a device signal |
| `expect[].limit_violations` | whole number from 0: [limit violations](#limit_violations) allowed; alone in its table |
| `stimulus` | table `"<device>.<drive>" = "<mode> <arguments>"`: [stimuli of this test](#devices-of-the-project-file) |

- Exactly one of `at` and `over`. Times in `0..stop`, `t1 < t2`.
- Values are strings with unit: time `s`, voltage `V`, current `A`. SI
  prefixes `f p n u m k M G T` (and `µ`) as in the part library (`"980 mV"`,
  `"500 us"`). A value without unit or with another unit is an error.
- Currents exist for the probed devices of `lohuwika run`: voltage sources and
  inductors. `i(R1)` of a resistor is no CSV column: E1442.
- Other keys of the project file (`[report]`, `[[sweep]]`, `[tolerance]`) are not read
  by `lohuwika test`; `[[devices]]` are ([project.md](project.md)).
- Unknown keys in a test, in `run` or in an `expect` entry are errors (E1440),
  so a file written for a newer LoHuWiKa fails loud.

**Stable keys.** The `[[tests]]` keys above are a fixed part of the later
INT-09 project sidecar format. INT-09 may add keys (for example `stimulus`,
device probes like `fan.speed`, `limit_violations`). It must not change or
remove them. That format is now the project file format 1.0
([project.md](project.md#format-version)); it added the keys below. Later versions may add keys too.

### Devices of the project file

`[[devices]]` of the project file ([project.md](project.md#devices)) are in the netlist of every
test. A test can probe them and set their drives:

```toml
[[tests]]
name = "fan runs"
run = { analysis = "tran", stop = "2 s" }
stimulus = { "strip.dim" = "constant 0.2" }
expect = [
  { probe = "fan.speed", at = "2 s", min = "1500 rpm" },
  { probe = "i(fan.v12)", over = "1 s..2 s", max = "0.5 A" },
  { limit_violations = 0 },
]
```

- `<device>.<signal>`: signal of the part (column `s(x<device>.<signal>)` of `lohuwika run`).
  `min` and `max` are in the unit of the signal (`rpm`, `%`, `degC`); a signal of unit `1` takes
  plain numbers (`"0.5"`). Another unit, or none for a signal with a unit: E1525, status `error`.
  A signal the part does not have: E1442, status `error`. A device that is not in `[[devices]]`:
  E1440 `probe '<probe>' must be v(<node>) or i(<device>)`, as before format 1.0; no test runs.
- `v(<device>.<node>)`: a pin or inner node of the device; `i(<device>.<pin>)`: current into the
  pin, as `--pin-current` of `lohuwika run` ([library.md](library.md)).
- `stimulus`: `.stim` text of a drive of a device, for this test only. It replaces the stimulus
  of the device for that drive. Unknown device: E1521; key not `<device>.<drive>`: E1520; drive and
  text: the codes of `.stim` (E0267, E0268, E0270).

### `limit_violations`

`{ limit_violations = <n> }` counts the violated [limits of library parts](ratings.md#limits-a-part-declares)
of the test run (each limit of each instance once, as `lohuwika run` lists them).

- Passes when the count is at most `<n>`. More: `fail`, `check` = `limit_violations max`, `probe` =
  `limit_violations`, `value` = the count, `unit` = `1`, `time` = start of the first violation.
- With this entry the first violated limit no longer fails the test on its own.
- `--ratings off` checks no limit: the count is 0.
- Not a whole number from 0, or another key in its table: E1440 (`limit_violations must be a whole
  number >= 0`, `limit_violations stands alone; unknown key '<k>' next to it`).

## Check semantics

- `at`: value at that time, linear between the two samples around it.
  `failure.time` = `at`.
- `over`: every sample with `t1 <= time <= t2` within the limits.
  `failure.time` = time of the first sample outside. No sample in the window:
  the value at `t1` counts.
- `min` is checked before `max`. A value below `min` fails `<probe> min`, above
  `max` fails `<probe> max`. NaN fails.
- `failure.value` = probe value at `failure.time`.
- A test passes when all its `expect` entries pass. The first failing entry in
  file order is reported.
- When all entries pass, the violated limit of a library part that comes first in time
  fails the test: `check` = `<instance> <limit> min` or `max`, `value` = the value furthest
  outside, `time` = start of the violation.

## Text output

One line per test on standard output, in run order:

```text
PASS <name> (<ms> ms)
FAIL <name>: <check> = <value> <unit> at <t> s (<ms> ms)
ERROR <name>: <code> <message>
<p> passed, <f> failed, <e> errors
```

- `<check>`: `<probe> min` or `<probe> max`.
- `<value>`: 3 significant digits, `<t>`: 6 significant digits (C `%g`). The
  JSON report has the full values.
- No `[[tests]]` in the file: one line `no [[tests]] in <file>`, exit 0.

## Test report 1.2 (`--json`)

One JSON object on standard output, nothing else on standard output:

```json
{"test_report_version": "1.2",
 "tests": [
  {"name": "settles", "status": "pass", "duration_ms": 2, "failure": null},
  {"name": "too fast", "status": "fail", "duration_ms": 1,
   "failure": {"check": "v(out) min", "probe": "v(out)",
               "value": 0.6321205142166393, "unit": "V", "time": 0.001, "limit": 0.98}},
  {"name": "bus", "status": "error", "duration_ms": 0, "failure": null,
   "message": "E1442 unknown probe 'v(vbus)' in test 'bus'"}
 ]}
```

| Field | Meaning |
|---|---|
| `test_report_version` | `"1.2"`. MAJOR changes when a field changes meaning or goes away; MINOR adds fields |
| `tests[]` | one entry per test run, in run order; `[]` without tests |
| `name` | test name |
| `status` | `pass`, `fail` or `error` |
| `duration_ms` | wall time of the test (simulation and checks), whole ms |
| `failure` | `null`, or for `fail`: `check`, `probe`, `value`, `unit` (`V`, `A`, or that of a limit), `time` (s). `value` is `null` when the value of a limit is not a number. Since 1.2 also `limit`: the broken limit in `unit` (`min` or `max` of the entry, the limit of the part, or the allowed count of `limit_violations`); `null` when it is not a number |
| `message` | only for `error`: `<code> <text>`, the code first |
| `comm_overrides` | next to `tests`, only with `[[comm_tolerance]]` in the project file: changed [timing tolerances](comm-tolerance.md#own-limits) with `protocol`, `mode`, `unit`, `old`, `new`, `reason`. The text report has one `notice:` line each before the last line |
| `limits` | since 1.1, only with library parts that declare limits: the violated ones, fields as in the [run report](report.md#json) |

Real output is one line. Readers ignore unknown fields.

## Exit codes

Same meaning as `lohuwika run`:

| Code | When |
|---|---|
| 0 | all tests pass, or no `[[tests]]` |
| 1 | project file error (E1303, E1304, E1440), or at least one test with status `error` |
| 2 | invalid command line, E1441, E1443 |
| 3 | at least one `fail` and no `error` |

One test with an error does not stop the others.

## Errors

| Code | Text | Exit |
|---|---|---|
| E1303 | `error E1303: cannot read project '<path>': <reason>`, as `lohuwika report`; also `no project file (*.lohuwika.toml)` | 1 |
| E1304 | `error E1304: invalid project file <file>:<line>: <problem>` (TOML syntax; `no netlist; [[tests]] need the key netlist`) | 1 |
| E1440 | `lohuwika: error E1440 invalid test in <file> line <n>: <problem>`; no test runs | 1 |
| E1441 | `lohuwika: error E1441 unknown test '<name>'`; no test runs | 2 |
| E1442 | `E1442 unknown probe '<probe>' in test '<name>'`: test status `error`, other tests run | 1 |
| E1443 | `lohuwika: error E1443 -o needs exactly one --test`; no file written | 2 |
| E1525 | `E1525 probe '<probe>' is in <unit>; <min\|max> is in <u>, in test '<name>'` (or `has no unit`): test status `error`, other tests run | 1 |
| E15xx | codes of the project file: [project.md](project.md#errors); no test runs | 1 |

E1440 problems: `test has no name`, `test name '<x>' given twice`,
`unknown key '<k>'` (also `in run`, `in expect entry`), `analysis '<a>' not
supported; only "tran"`, `expect entry has both at and over; give one`,
`expect entry needs at or over`, `expect entry needs min or max`,
`min '<v>' has no unit; expected V`, `min '<v>' has unit A; expected V`,
`over '<r>': start must be before end`, `time '<t>' outside 0..<stop> s (run
stop)`, `probe '<p>' must be v(<node>) or i(<device>)`, `min is greater than
max`, missing `run`, `stop` or `expect`. `<n>`: line of the key, or of the
`[[tests]]` header or `expect` entry when a key is missing.

A test whose simulation fails has status `error` with the code and text of
`lohuwika run`: netlist errors (E1000 ..., E1012) and `E1013 simulation failed:
<reason>`. A netlist error hits every test; a failure that depends on `stop`
only the tests that run that far.

A netlist with `.step` hits every test too: `lohuwika test` runs each test once, so it would see only the value of the
`.param` line. The test has status `error`, nothing runs and `-o` writes no file (LoHuWiKa#317):

```text
rc.cir:5: error E1012: .step in line 5: lohuwika test does not run steps; use lohuwika run with .check
```

The line is the first `.step` line. A `.step` line that `lohuwika run` refuses (syntax, in an include file) has the code and
text of `lohuwika run` (E1050, E1051, E1053). For checks over all steps use `.meas` and `.check` in the netlist
([step.md](step.md)).

## Not yet

- Tests over the steps of `.step`.
- Tests over the `[[sweep]]` steps or the `[tolerance]` runs of the project file: `lohuwika test`
  runs every test once at nominal values and says so in one `notice:` line ([project.md](project.md#lohuwika-test-project)).
- `--threads`: with LoHuWiKa#008, as for `lohuwika run`.
- Other analyses than `tran`.
