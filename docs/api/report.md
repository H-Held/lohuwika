# Run report files (`--report json|junit|html`)

PDF report of chosen checks (`lohuwika report`): see
[PDF report](#pdf-report-lohuwika-report) below.

Results of `lohuwika run` as files for CI systems and AI: JSON with a versioned
schema, JUnit XML that GitHub, GitLab and Jenkins show as test results, and one
[HTML page](#html-page) for people.
Tickets: LoHuWiKa#055, LoHuWiKa#142 (report 1.1, `time`). Measurements and checks: [measurements.md](measurements.md).

```sh
lohuwika run rc.cir -o rc.csv --report json rc.json --report junit rc.xml
```

- `--report <format> <file>`, formats `json`, `junit` and `html`. The option may
  repeat; each path only once.
- The files are written after the run, also when a check fails (exit 3) or
  the netlist or the simulation fails (exit 1). The exit code stays as
  without `--report` (0, 1 or 3), see
  [exit codes](measurements.md#exit-codes-of-lohuwika-run).
- Command line errors (exit 2, e.g. no netlist): no report file.
- CSV on standard output or `-o`, the table and the messages on standard
  error are the same as without `--report`.

## JSON

Schema: [report.schema.json](report.schema.json) (JSON Schema 2020-12).
`report_version` changes when fields change.

```json
{
  "duration_ms": 17,
  "errors": [],
  "measurements": [
    {
      "max": 5.1,
      "min": 4.9,
      "name": "vmax",
      "result": "PASS",
      "time": 0.02,
      "unit": "V",
      "value": 4.999999971990374
    },
    {
      "max": null,
      "min": null,
      "name": "rise",
      "result": "-",
      "time": 0.0033025762055512533,
      "unit": "s",
      "value": 0.0021972035929898517
    }
  ],
  "lohuwika": "0.1.0-dev",
  "netlist": "rc.cir",
  "report_version": "1.4",
  "status": "ok"
}
```

| Field | Meaning |
|---|---|
| `report_version` | `"1.4"` |
| `lohuwika` | version of LoHuWiKa |
| `netlist` | netlist path as given on the command line |
| `status` | `ok` (exit 0), `failed` (exit 3, a check failed), `error` (exit 1) |
| `duration_ms` | wall time of reading, simulating and measuring, whole ms |
| `measurements` | one entry per `.meas` in netlist order: `name`, `value` (full precision; `null` when undefined), `time` (s, full precision, or `null`; [below](#time-of-a-measurement)), `unit`, `min`, `max` (limits of its `.check` or `null`), `result` (`PASS`, `FAIL`, `-` without check) |
| `errors` | `{code, message}`: E1001 when checks failed, the netlist errors, or the simulation error |
| `mode`, `fast_level_asked`, `fast_level` | only in fast mode ([fast-mode.md](fast-mode.md)): `"fast"`, the level asked for (1 to 3) and the level of the result (lower after a Newton failure, `null` when the run went back to the normal mode) |
| `power_states` | only with library parts that have power states ([power.md](power.md)): one entry per part, domain and state with `part`, `domain`, `state`, `time_s` (s), `energy_j` (J, from the supply pins into this domain) |
| `limits` | only with library parts that [declare limits](ratings.md#limits-a-part-declares) and without `--ratings off`: one entry per violated limit, sorted by first time; `[]` without a violation; absent for `.step`, `--mc` and `--wc`. `instance`, `part` (id), `effect` (`damage` or `malfunction`), `name`, `unit`, `worst` (value furthest outside) at the time `worst_at`, `limit` that it violates, `side` of it (`min` or `max`), `worst` and `limit` are `null` when they are [not a number](ratings.md#limits-a-part-declares) or infinite, `first` (s, start of the first violation), `outside` (s, total time), `message` (text of the part or `null`) |
| `comm_overrides` | only with `[[comm_tolerance]]` in the project file ([comm-tolerance.md](comm-tolerance.md#own-limits)): `protocol`, `mode`, `unit` (`%` or `Hz`), `old` (`null` when not known), `new`, `reason` |

Keys are sorted by name. Numbers are JSON numbers with full precision.

### Time of a measurement

`time`: the time the reported value belongs to (same meaning as
`failure.time` of `lohuwika test`). For example, Studio moves its waveform
cursor there.

| Function | `time` |
|---|---|
| `find ... at=<t>` | `t` |
| `max`, `min` | first point of the window with that value; a window end is interpolated as the value is. Flat signal: start of the window |
| `trig ... targ ...` | time of the `targ` crossing (end of the measured interval), interpolated between samples as the value |
| `avg`, `rms`, `pp`, `integ`, `duty` | `null` (value of a window, no single time) |
| `i_step` | `at` |
| `i_peak` | first point of the window with that absolute value |
| any, value `null` (e.g. `targ not reached`) | `null` |

### Version history

| Version | Change |
|---|---|
| 1.0 | first version (LoHuWiKa#055) |
| 1.1 | new field `time` in every entry of `measurements` (LoHuWiKa#142); all 1.0 fields unchanged |
| 1.2 | new optional field `power_states` (LoHuWiKa#106); all 1.1 fields unchanged |
| 1.3 | new optional fields `mode`, `fast_level_asked`, `fast_level` (LoHuWiKa#164); all 1.2 fields unchanged |
| 1.4 | new optional fields `limits` (LoHuWiKa#177) and `comm_overrides` (LoHuWiKa#041); all 1.3 fields unchanged |

The schema describes the current version (1.4); a 1.0 report has no `time`.
`lohuwika report` reads all.

## JUnit XML

```xml
<?xml version="1.0" encoding="UTF-8"?>
<testsuite name="rc.cir" tests="2" failures="1" errors="0" time="0.017">
  <testcase name="vmax" classname="rc.cir"/>
  <testcase name="rise" classname="rc.cir">
    <failure message="value 0.0021972 s outside [-, 0.002]"/>
  </testcase>
</testsuite>
```

- One `<testsuite>` named after the netlist file (without directory).
- One `<testcase>` per `.check`; a failed check has
  `<failure message="value <v> <unit> outside [<min>, <max>]"/>` (6
  significant digits, `-` for a missing limit, `undefined` for an undefined
  value).
- Netlist or simulation error (exit 1): one testcase `simulation` with
  `<error message="<code>: <text>"/>`; several errors joined with `; `.
- No `.check`: `tests="0"`.
- Fast mode ([fast-mode.md](fast-mode.md), LoHuWiKa#164): `<properties>` as the first
  child of `<testsuite>` with `mode` (`fast`), `fast_level_asked` and `fast_level` (`normal`
  when the run went back to the normal mode). Without fast mode no `<properties>`.
- Attribute values are escaped (`&`, `<`, `>`, `"`, `'`, tab and line breaks).

## HTML page

LoHuWiKa#071. One file to send to a colleague or to keep with a CI run. It opens offline in every
browser: no scripts, no links to other files, every text escaped.

```sh
lohuwika run buck.cir -o buck.csv --report html buck.html --report-signals "v(out),i(R1)"
```

- Content: result, LoHuWiKa version, date (UTC), run time, analysis settings; errors; the table of
  the measurements with PASS and FAIL; violated [part ratings and limits](ratings.md); warnings and notices;
  curves; the text of the netlist file (not of its include files).
- `--report-signals <list>`: the signals of the curves, separated by commas: `v(<net>)`,
  `v(<a>,<b>)`, `i(<element>)` (also of a resistor). Without it: the node voltages in the order of
  the CSV, at most 20. When there are more, the page and standard error say
  `20 of <n> signals shown; use --report-signals`.
- Plots: one row of plots per unit (V, then A), at most 5 signals in each, time axis and value axis
  with units, grid, legend. A curve keeps the largest and smallest value of each of its 2000 pixel
  columns, so a short spike stays visible. 20 signals with 100 000 points: below 5 MB.
- `--window` limits the plots too. `--save` and `--record checks` only change the CSV; the run then
  keeps every signal in memory. `--record none`, `.op` alone and a failed run have no curves.
- Paths: messages name files in the folder of the netlist without this folder, files of a `--library`
  folder with its last part only, any other file below the home folder with `~`. The same holds for these
  folders themselves; the folder of the netlist is `.`. Other absolute paths
  and the netlist text are not changed: look at them before you share the page.

## Codes

| Code | Text | Exit |
|---|---|---|
| E0510, E0511 | temperature ([temperature.md](temperature.md)) | 1; a wrong `--temp` 2 |
| E1010 | `lohuwika: error E1010: unknown report format '<f>'; known: json, junit, html` | 2, nothing written |
| E1011 | `lohuwika: error E1011: cannot write report <path>: <reason>` | 1; CSV and other reports are still written |
| E1012 | in the report: netlist error without own code (file not readable, invalid line) | 1 |
| E1013 | in the report: simulation failed, or CSV file (`-o`) not writable | 1 |
| E1014 | `lohuwika: error E1014: --report path <p> given twice` | 2, nothing written |
| E1015 | `lohuwika: error E1015: --report-signals: unknown signal '<s>'` | 2, nothing written |
| E1040 | operating point did not converge ([operating-point.md](operating-point.md)) | 1 |
| E1041 to E1043 | DC sweep ([dc-sweep.md](dc-sweep.md)) | 1 |
| E1150 to E1157 | harmonic balance ([hb.md](hb.md)) | 1 |
| E1160 to E1162 | small-signal analysis ([ac-analysis.md](ac-analysis.md)) | 1 |
| E1170, E1171 | noise analysis ([noise-analysis.md](noise-analysis.md)) | 1 |
| E1180 to E1184 | pole-zero analysis ([pole-zero.md](pole-zero.md)) | 1 |

Errors with their own code (E1000, E1002 to E1004) keep it in the report.

## PDF report (`lohuwika report`)

Printable report per project: which checks ran, PASS/FAIL, values, limits,
plots, netlist lines. Made from result files; it does not simulate.
Regenerates itself with `--watch`. Ticket: LoHuWiKa#096.

```sh
lohuwika run circuit.cir -o circuit.csv --report json circuit.json
lohuwika report circuit.cir --pdf report.pdf
lohuwika report circuit.cir --list-checks
lohuwika report circuit.cir --pdf report.pdf --watch
```

### Command line

```text
lohuwika report <project|netlist|folder> --pdf <file> [--checks <list>]
              [--exclude <list>] [--date <ISO>] [--watch] [--library <dir>]
lohuwika report <project|netlist|folder> --list-checks
```

| Option | Meaning |
|---|---|
| `<project>` | project file `<name>.lohuwika.toml` |
| `<netlist>` | netlist; `<stem>.lohuwika.toml` next to it is read if it exists |
| `<folder>` | its only `*.lohuwika.toml`; without one, its only `*.cir` or `*.sp` is the netlist |
| `--pdf <file>` | write the report. Written to a temporary file in the same folder, then renamed: an old report stays unchanged when writing fails |
| `--checks <list>` | comma separated names or patterns; wins over `[report] checks`. An empty list (`""`, `","`) is a usage error: `lohuwika: error: option --checks needs at least one name or pattern`, exit 2 |
| `--exclude <list>` | comma separated names or patterns; wins over `[report] exclude` |
| `--date <ISO>` | date on the title page, `YYYY-MM-DDTHH:MM:SSZ`; default now (UTC) |
| `--watch` | after the first report, write it again when an input changes (below) |
| `--library <dir>` | part library of the netlist, as for [`run`](library.md); may repeat (LoHuWiKa#106) |
| `--list-checks` | print every selectable check, sorted by name: `<name><TAB><source file>`. Not with `--pdf` or `--watch` |

Exit codes: 0 report written (also when checks FAIL), 1 error (codes below),
2 invalid command line. One line `report: wrote <file> (<n> checks, <m> FAIL)`
on standard output.

### Project file

`<name>.lohuwika.toml`. Only `netlist` and `[report]` are read here; other keys
belong to other parts of the project file and are not checked.

```toml
netlist = "circuit.cir"          # relative to the project file

[report]
title = "Buck converter 12 V to 5 V"   # default: file name without .lohuwika.toml
checks = ["vout*", "layout.kelvin.*"]  # default: all checks
exclude = ["ripple"]
sources = ["../results/board-dc.json"] # further result files
```

- `checks`, `exclude`: names or patterns. `*` any text, `?` one character,
  everything else literal, case sensitive.
- Every pattern in `checks` (or `--checks`) must match at least one check
  (E1300).
- A check that `checks` names without pattern and `exclude` matches is left
  out with `notice: check '<name>' excluded` on standard error.
- Unknown keys in `[report]`: E1304.

### Check sources

The project folder (folder of the project file or netlist) is searched for
`*.json` files, without subfolders. JSON files of other tools are ignored.
`[report] sources` adds files elsewhere; these must be readable results
(E1305). The title page lists every source with file name and modification
time (UTC). A run report of a fast run shows `run, fast <level>` as kind
(`run, fast off` when the run went back to the normal mode), also on the page of
each of its checks (LoHuWiKa#164).

| Source | Made by | Checks |
|---|---|---|
| run report | `lohuwika run --report json <file>` ([above](#json)) | one per `.meas`: name as in the netlist; result `PASS`, `FAIL` or `-` (no `.check`); kind = function (`max`, `find`, `trig/targ`, ...), `meas` when the netlist is not readable. A run that stopped with an error: one check `run`, FAIL. Checks of the supply current (`i_step`, `i_peak`, [power.md](power.md)) like any other |
| waveforms | `lohuwika run -o <file>`: `<report stem>.csv` next to the run report, else `<netlist stem>.csv` next to the netlist | none; curves of the plots |
| layout result | `lohuwika layout <tool> <board> --json > <file>.json` ([layout.md](layout.md#json---json)) | `layout.<tool>`: number of findings, limit 0; one `layout.<tool>.<kind>.<item>` per finding, FAIL. With `--group`: `layout.<tool>.<group>...` |
| emission result | `lohuwika emi <result> --probe <node> --limit <limit> --json <file>` ([emi.md](emi.md)) | `emi.<probe>.<detector>`: worst margin in dB, limit 0 dB; `-` without a limit for the detector |

Robustness and tolerance results (LoHuWiKa#063) are not there yet; they are
added as source when their result file exists.

Names that occur in two sources get the source file stem as prefix
(`rc.vmax`, `buck.vmax`). A run report older than its netlist is marked
`(older than netlist)` on the title page. The netlist named in a run report
is read relative to the report's folder; the project netlist wins when the
file name is the same.

### Content

A4 portrait, PDF 1.7. Font: own stroke font of LoHuWiKa, embedded as Type 3
font (ASCII; other characters print as `?`).

- Title page: project name, LoHuWiKa version, date (UTC), Git commit when the
  folder is in a Git checkout (read from `.git`, Git is not run), netlist,
  number of checks, sources.
- Summary: number, check, kind, value, limit `[min, max] unit` (`-` = no
  limit), result.
- One page per check: source, kind, value, limit, result, finding or error
  text; plot; netlist excerpt (`.meas` and `.check` lines and the element
  lines that name a measured net or element, at most 8).
- Plot with waveforms (a CSV exists and has the signal): curves over time,
  `time [s]`, `signal [V]` or `[A]`, grid, legend; for `max`, `min`, `avg`,
  `rms` and `find` also the limits and the value as dashed lines. Else a
  limit chart: value axis with unit, pass band, limits, value, grid, legend.
  Findings have no number and no plot.
- Same input gives the same bytes except the date (`--date` fixes it).

### Watch (`--watch`)

Watched: every file in the project folder (except the report), the project
file, the netlist, every source. The files are polled every 100 ms. After a
change and 500 ms without further change the report is written again, so it
is new within 2 s after the last change. Each time one line:

- `report: regenerated <file> (<n> checks, <m> FAIL)` on standard output;
- or `report: regeneration failed: <error>` on standard error. The old PDF
  stays unchanged; watching continues.

When the first report fails, `lohuwika report` ends with exit 1. Ctrl+C ends
watching with exit 0.

### Codes of `lohuwika report`

| Code | Text | Exit |
|---|---|---|
| E1300 | `error E1300: report check pattern '<p>' matches no check` | 1 |
| E1301 | `error E1301: cannot write report '<file>': <os reason>` | 1, old report unchanged |
| E1302 | `error E1302: no check results found; run the project first` | 1 (also `--list-checks`) |
| E1303 | `error E1303: cannot read project '<path>': <reason>` (also `several project files (<a>, <b>)`), `error E1303: cannot read netlist '<path>': <reason>` | 1 |
| E1304 | `error E1304: invalid project file <file>:<line>: <problem>` | 1 |
| E1305 | `error E1305: cannot read report source '<file>': <reason>` (`[report] sources` only) | 1 |
| E1306 | `error E1306: report selects no check (all excluded)`; `(empty check list)` for `[report] checks = []` | 1 |
| E1307 | `error E1307: invalid --date '<d>'; expected YYYY-MM-DDTHH:MM:SSZ` | 2 |

An invalid netlist gives its own errors (E1000, ...) and exit 1. E1308 and
E1309 are reserved.
