# LoHuWiKa part library format, version 0.2

Status: draft for review. Format version string: `"0.2"`; files with `"0.1"`
stay valid.

This document is normative for the part library. Where it says "must", the
validator `lohuwika-libcheck` reports an error when the rule is broken; where it
says "should", it reports a warning. Each rule names its diagnostic code in
brackets, for example [E0004]. The long explanation of a code is printed by
`lohuwika-libcheck explain <code>` and stored in [docs/errors/](docs/errors/).

A machine-readable form of the data model is in
[schema/part.schema.json](schema/part.schema.json) and
[schema/library.schema.json](schema/library.schema.json) (JSON Schema draft
2020-12, applied to the TOML data after conversion to JSON). The schemas help
editors and language models; the validator is the reference, because many
rules (units, references, expressions, CSV files) cannot be written in JSON
Schema.

Contents:

1. [Files and encoding](#1-files-and-encoding)
2. [Library manifest](#2-library-manifest-librarytoml)
3. [Merging libraries](#3-merging-libraries)
4. [Part file](#4-part-file)
5. [Values, quantities and units](#5-values-quantities-and-units)
6. [Pins](#6-pins)
7. [Parameters](#7-parameters)
8. [Features](#8-features)
9. [Models](#9-models)
10. [Loads](#10-loads)
11. [State machines](#11-state-machines)
12. [Noise and interference sources](#12-noise-and-interference-sources)
13. [Curves and CSV data files](#13-curves-and-csv-data-files)
14. [Reference tests](#14-reference-tests)
15. [Expressions](#15-expressions)
16. [Mapping to simulation elements](#16-mapping-to-simulation-elements)
17. [Using a part in a circuit](#17-using-a-part-in-a-circuit)
18. [Versioning of this format](#18-versioning-of-this-format)

## 1. Files and encoding

- Part files and manifests are TOML 1.0, UTF-8, file extension `.toml`.
  A TOML syntax error is [E0001]; a file that cannot be read is [E0002].
- Every file starts with a licence comment, for part data
  `# SPDX-License-Identifier: CC-BY-4.0`. The validator does not read
  comments; the `license` key is what counts (section 4.2).
- Every file has a top-level `format_version`, `"0.2"` or `"0.1"`. A missing or
  unsupported version is [E0003]. `[ratings]` (section 6.1) and `[[limits]]` (section 6.2)
  need `"0.2"` [E0003].
- Keys are lower case with underscores. A key that is not defined by this
  specification is an error [E0004]; the validator suggests the closest known
  key. Unknown keys are never ignored silently.
- A required key that is missing is [E0005]. A value of the wrong TOML type
  (for example a string where a boolean is expected) is [E0006]. A string that
  must be one of a fixed set of words is [E0007].
- Keys that exclude each other (for example `type` and `part` on an element)
  must not both be set, and when one of them is required, exactly one must be
  set [E0072].

## 2. Library manifest (`library.toml`)

A library is a directory with a file `library.toml`:

```toml
# SPDX-License-Identifier: CC-BY-4.0
format_version = "0.1"

[library]
name = "lohuwika-generic"          # required, ^[a-z][a-z0-9_-]*$
version = "0.1.0"                # required, semantic version
description = "Generic parts"    # required
license = "CC-BY-4.0"            # required, default licence of the parts
authors = ["The LoHuWiKa Authors"] # optional
parts = ["parts/*.toml", "parts/loads/*.toml"]  # required, paths or globs
exclude = ["parts/drafts/*.toml"]               # optional

[[dependencies]]                 # optional, any number
name = "acme-sensors"            # library name expected in the target manifest
path = "../acme-sensors"         # directory or path to its library.toml
version = ">=1.2.0, <2.0.0"      # optional version requirement

[[overrides]]                    # optional, any number
id = "generic_temp_sensor_1wire" # part id that this library replaces
library = "acme-sensors"         # library whose part is replaced
reason = "Measured conversion current"   # required
```

Rules:

- `parts` entries are paths relative to the manifest, with `/` as separator.
  `*` matches any characters except `/`, `?` matches one character, `**`
  matches any number of directories. An entry without wildcards must name an
  existing file [E0002]. A pattern that matches no file is a warning [W0120].
- The library name follows the identifier rule above [E0012]; the version is
  a semantic version `MAJOR.MINOR.PATCH` with optional `-prerelease` [E0014]. The
  parts of a prerelease between the dots are not empty, and numbers have no
  leading zeros: `1.0.0-rc.1`, not `1.0.0-rc.01`.
- A dependency `path` must lead to a manifest [E0121] whose `name` equals the
  dependency `name` [E0121]. If `version` is given, the dependency version
  must satisfy it [E0122]. Version requirements are a comma-separated list of
  comparators `=`, `>`, `>=`, `<`, `<=`, `^` (same major version, at least the
  given version; with major version 0 also the same minor version:
  `^0.2.0` accepts `0.2.5`, not `0.3.0`) and `~` (same major and minor version, at least the given
  version); all comparators must hold.
- Dependency cycles are errors [E0126].
- Part ids must be unique inside one library [E0011].

When `lohuwika-libcheck check` is given a directory, a `library.toml` in it (or
in any subdirectory) makes that subtree a library: its files are checked only
if the manifest lists them. Other `.toml` files are checked as loose part
files that are used together.

## 3. Merging libraries

Several libraries can be used together, either through `[[dependencies]]` or
with `lohuwika-libcheck merge a/library.toml b/library.toml -o out/`.

Order: libraries are ordered by dependency, dependencies first (depth first,
in the order they are listed). For `merge`, the command line order is used;
each later library is treated as depending on all earlier ones.

When two libraries define the same part id:

1. If the later library has an `[[overrides]]` entry for that `id` whose
   `library` names the earlier library, the later part replaces the earlier
   one. This is how a company library replaces a generic part.
2. Otherwise, if both part files and all their data files have identical
   content (after normalising line endings), the part is kept once and a
   warning is given [W0124].
3. Otherwise the merge fails with a conflict [E0123]. The message names both
   files and both part versions, and the data files that differ when the part
   files are identical. Fix it by adding an override, by renaming
   one part, or by removing one of them.

An `[[overrides]]` entry whose `id` is not defined by the named library is an
error [E0125]: it would hide a typo.

`lohuwika-libcheck merge` writes a new library to the output directory:
`library.toml` (name `merged`, version `0.0.0`, its `parts` list naming every
kept part file) and a copy of every kept part file and the data files it
uses, below a directory per source library (`out/<library-name>/...`). Part
files and data files are copied byte for byte. A part file keeps its path inside its library.
A part file from outside of the library directory, or one whose name differs
from another only in case, goes to `out/<library-name>/external/<part id>/`.
Nothing is written outside of `out/`, and a file there is replaced only with
`--force`, but never a file of a source library. The option `--on-conflict=error|first|last`
changes rule 3 for one run (`error` is the default).

The merged library has no `[[overrides]]`; the record of what was replaced is
printed to the terminal and stored in `out/MERGE_REPORT.json`.

## 4. Part file

One part per file. File name: the part id plus `.toml`, for example
`generic_resistor.toml` (recommended, not checked).

```toml
# SPDX-License-Identifier: CC-BY-4.0
format_version = "0.1"

[part]
id = "generic_resistor"
name = "Resistor"
version = "0.1.0"
category = "passive/resistor"
description = "Ideal linear resistor with optional temperature coefficient."
compatible = []
author = "The LoHuWiKa Authors"
license = "CC-BY-4.0"
quality = "draft"
tags = ["passive"]

[part.source]
kind = "textbook"
title = "Ohm's law; temperature coefficient as in common SPICE resistor models"

[[pins]]
name = "p"
role = "analog"

[[pins]]
name = "n"
role = "analog"

[[parameters]]
name = "resistance"
type = "real"
unit = "Ohm"
default = "1 kOhm"
min = "1 mOhm"
tolerance = { relative = 0.01, distribution = "uniform" }

[model]
kind = "primitive"
element = "R"
nodes = ["p", "n"]
params = { r = "{resistance}" }

[[tests]]
name = "ohms_law"
analysis = "op"
[[tests.stimulus]]
name = "v1"
nodes = ["p", "n"]
source = "voltage"
waveform = "dc"
value = "1 V"
[[tests.expect]]
probe = "I(p)"
value = "1 mA"
rel_tol = 1e-6
```

### 4.1 Top-level keys

| Key | Type | Required | Meaning |
|---|---|---|---|
| `format_version` | string | yes | `"0.2"` or `"0.1"` |
| `part` | table | yes | identity and provenance |
| `pins` | array of tables | yes | at least one pin |
| `ratings` | table | no | highest voltage, current and power, see 6.1 |
| `limits` | array of tables | no | range in which the part works, see 6.2 |
| `parameters` | array of tables | no | user-visible parameters |
| `drives` | array of tables | no | driving quantities such as irradiance or speed, see 6.3 |
| `reference_layout` | table | no | places of the capacitors in the layout of the manufacturer, see 6.4 |
| `fuse` | table | no | ratings and time-current curve of a fuse, see 13.6 |
| `features` | array of tables | no | optional behaviours |
| `curves` | array of tables | no | CSV-based curves |
| `model` | table | yes | how the part is simulated |
| `registers` | table | no | built-in model with registers, see 9.6 |
| `tests` | array of tables | no (warning [W0110] if absent) | reference tests |

### 4.2 `[part]`

| Key | Type | Required | Rule |
|---|---|---|---|
| `id` | string | yes | `^generic_[a-z0-9_]+$` [E0010]. Never a vendor part number. |
| `name` | string | yes | Short human-readable name. |
| `version` | string | yes | Semantic version of this part file [E0014]. Increase it when the model changes. |
| `category` | string | yes | Lower-case path, `^[a-z0-9_]+(/[a-z0-9_]+)*$` [E0012]. Top levels in use: `passive`, `semiconductor`, `analog`, `power`, `switch`, `load`, `motor`, `sensor`, `led`, `noise`. |
| `description` | string | yes | What the model covers and what it leaves out. |
| `compatible` | array of strings | no | Real part numbers this model approximates, e.g. `["WS2812B"]`. Only here may vendor names appear. |
| `author` | string | yes | Person or organisation that wrote the file. |
| `license` | string | yes | SPDX identifier. Accepted for part data: `CC-BY-4.0`, `CC0-1.0` [E0021]. |
| `quality` | string | yes | `draft`, `datasheet`, `measured`, `vendor-verified` [E0007], see 4.4. |
| `tags` | array of strings | no | Free search words. |
| `source` | table | yes | Where the values come from, see 4.3. |

### 4.3 `[part.source]`

| Key | Type | Required | Meaning |
|---|---|---|---|
| `kind` | string | yes | `datasheet`, `application_note`, `standard`, `measurement`, `spice_model`, `textbook`, `estimate` |
| `title` | string | yes | Document title, or a short description for `textbook`/`estimate` |
| `vendor` | string | for `datasheet`, `application_note`, `spice_model` | Publisher of the document |
| `document_id` | string | no | Vendor document number |
| `revision` | string | for quality `datasheet` | Revision or date printed on the document |
| `section` | string | for quality `datasheet` | Section, table or figure the values come from |
| `date` | string | for `measurement` | ISO date `YYYY-MM-DD` of the measurement |
| `url` | string | no | Where the document can be found. Do not copy it into the repository. |
| `model_license` | string | for `spice_model` | SPDX identifier of the SPICE model the values were taken from |
| `notes` | string | no | Anything a reviewer should know |

A `source` without `title`, or without a field required for its `kind`, is
[E0020]. For `kind = "spice_model"`, `model_license` must be an openly
licensed SPDX identifier (`CC0-1.0`, `CC-BY-4.0`, `MIT`, `BSD-2-Clause`,
`BSD-3-Clause`, `Apache-2.0`, `Zlib`) [E0021]. Vendor models with proprietary
terms must never be converted into library parts.

### 4.4 Quality levels

| Level | Meaning | Extra requirements [E0022] |
|---|---|---|
| `draft` | Plausible values, not checked against a single document. | none |
| `datasheet` | Every value is traceable to one datasheet revision. | `source.kind` is `datasheet`, `application_note` or `standard`; `source.vendor` (not for `standard`), `source.revision`, `source.section`; at least one `[[tests]]` |
| `measured` | Values were measured on real parts. | `source.kind = "measurement"`, `source.date`, at least one `[[tests]]` |
| `vendor-verified` | Confirmed by the manufacturer. | Not available before signatures exist (roadmap stage 5); always an error in format 0.1. |

## 5. Values, quantities and units

### 5.1 Value forms

Wherever this specification says *value*, three forms are accepted:

| Form | Example | Meaning |
|---|---|---|
| TOML number | `1000`, `4.7e-6` | In the unit of the field, no prefix |
| Quantity string | `"4.7 kOhm"`, `"100mA"`, `"10k"` | Number, optional SI prefix, optional unit |
| Expression string | `"{resistance * 2}"` | Expression (section 15) in braces |

Fields that are always expressions (`expr`, `probe`, `input`, `on`, `when`,
`actions`) take the expression without braces; with braces: [E0080]. Only
`value` and `when` of `[[limits]]` (section 6.2) also accept braces.

### 5.2 Quantity strings

Grammar: `number [space] [prefix] [unit]`, where `number` is a decimal number
with optional exponent. The SI prefixes are case sensitive:

| `f` | `p` | `n` | `u` or `µ` | `m` | `k` | `M` | `G` | `T` |
|---|---|---|---|---|---|---|---|---|
| 1e-15 | 1e-12 | 1e-9 | 1e-6 | 1e-3 | 1e3 | 1e6 | 1e9 | 1e12 |

Here `M` means mega and `m` means milli. This differs from SPICE netlists and
from expressions (section 15), where suffixes are case insensitive and `meg`
means mega. Quantity strings carry units, so the SI rule is the safe one.

The text after the number is first compared with the unit list as a whole,
then as prefix plus unit, then as a bare prefix. `"5 m"` is therefore five
metres, not five milli-units. A string that does not fit the grammar is
[E0032].

If a unit is written, it must equal the unit of the field [E0031]. Prefixes
are applied; units are not converted (a value in `degC` is not converted to
`K`). A value without unit is taken in the unit of the field.

Every number is finite: `nan`, `inf` and a number above about 1.7e308 (with its
prefix, as in `"1e308 kV"`) are errors, [E0033] in a field, [E0080] in an
expression, [E0091] in a data file. Leave a limit out when there is none.

### 5.3 Units

Units are written exactly as in this list [E0030]. Use `"1"` for
dimensionless values.

| Unit | Quantity | Unit | Quantity |
|---|---|---|---|
| `1` | dimensionless | `%` | percent (value 50 means 50 %) |
| `V` | voltage | `A` | current |
| `Ohm` | resistance | `S` | conductance |
| `F` | capacitance | `H` | inductance |
| `W` | power | `J` | energy |
| `C` | charge | `s` | time |
| `Hz` | frequency | `K` | temperature or temperature difference |
| `degC` | temperature | `m` | length |
| `kg` | mass | `N` | force |
| `N*m` | torque | `rad` | angle |
| `rad/s` | angular speed | `rpm` | revolutions per minute |
| `kg*m^2` | moment of inertia | `V*s/rad` | back-EMF constant |
| `N*m/A` | torque constant | `N*m*s/rad` | viscous friction |
| `Ohm/m` | resistance per length | `A/m` | current per length |
| `1/m` | count per length | `V/s` | slew rate |
| `V/sqrt(Hz)` | voltage noise density | `A/sqrt(Hz)` | current noise density |
| `K/W` | thermal resistance | `J/K` | heat capacity |
| `V/K` | voltage temperature coefficient | `1/K` | linear temperature coefficient |
| `1/K^2` | quadratic temperature coefficient | `A/V^2` | MOSFET transconductance parameter |
| `1/V` | channel-length modulation | `sqrt(V)` | body effect |
| `bit/s` | data rate | `dB` | ratio in decibel |
| `m^2` | area, dipole moment per ampere | `W/m2` | irradiance |
| `m/s` | speed | `km/h` | speed |

A value that is outside `min`/`max`, or negative where only positive values
make sense (pin limits, tolerances), is [E0033]. `min` greater than `max` is
[E0034].

## 6. Pins

```toml
[[pins]]
name = "vdd"                 # required, ^[A-Za-z0-9_]+$
role = "power"               # required
description = "Supply"       # optional
reference = "gnd"            # optional, pin the voltage limits refer to
abs_max_voltage = "6 V"      # optional
abs_min_voltage = "-0.5 V"   # optional
abs_max_current = "50 mA"    # optional, magnitude
driver = "push_pull"         # optional, outputs only
```

- Any number of pins (at least one). Names are unique within the part [E0013]
  and follow `^[A-Za-z0-9_]+$` [E0012]. Order matters: an instance that lists
  nodes as an array connects them in pin order.
- `role`: `power`, `ground`, `input`, `output`, `bidirectional`, `analog`
  [E0007].
- `driver` (for `output` and `bidirectional`): `push_pull`, `open_drain`,
  `tristate` [E0007].
- `reference` must name another pin [E0040]. Without `reference`, voltage
  limits refer to the first pin with role `ground`, or to the simulation
  ground if there is none.
- `abs_max_voltage`, `abs_min_voltage` are values in `V`; `abs_max_current`
  is a non-negative value in `A` [E0033]. These are limits, not operating
  conditions: `lohuwika run` checks them like limits with the effect `damage`
  (section 6.2), under the names `<pin>.abs_max_voltage` and so on.
  Expressions are not allowed here [E0006].
- Every pin should be used by the model [W0041].

### 6.1 Ratings (`[ratings]`)

```toml
[ratings]
vmax = "50 V"       # optional, highest voltage between any two pins
imax = "200 mA"     # optional, highest current into any pin
pmax = "1 W"        # optional, highest power into the part at any time
pavg = "250 mW"     # optional, highest power into the part averaged over the run
```

- Limits of the whole part, as magnitudes. `lohuwika run` reports every limit a run
  exceeds ([docs/api/ratings.md](../docs/api/ratings.md)); the results do not depend
  on them.
- Each value is positive [E0033]. Expressions are not allowed [E0032].
- Needs `format_version = "0.2"` [E0003].

### 6.2 Limits (`[[limits]]`)

```toml
[[limits]]
name = "undervoltage"            # required, unique among the limits
effect = "malfunction"           # required: damage or malfunction
value = "V(vin, gnd)"            # required, expression (section 15)
unit = "V"                       # required, unit of value, min and max
min = "{v_out + v_dropout}"      # min, max or both
when = "V(en, gnd) > 1"          # optional, the limit counts only while this is true
min_time = "10 us"               # optional, default 0 s
message = "input too low"        # optional, text for the user
```

- The range in which the part works. `damage`: outside of it the part may be destroyed.
  `malfunction`: outside of it the part does not work as specified.
- `lohuwika run` reports every violated limit as an error
  ([docs/api/ratings.md](../docs/api/ratings.md#limits-a-part-declares)). The results do
  not depend on the limits.
- `value` and `when` use pins, parameters and signals. `I(<pin>)` puts a 0 V source in
  series with the pin.
- `min` and `max` are quantities or expressions of parameters. At least one is needed
  [E1471], and `min` must not be above `max` [E1472]. A value at the limit is allowed.
- A `value`, `min` or `max` that is not a number (`sqrt(-1)`) is a violation while `when` is true.
- A bound that names a parameter of a disabled feature does not apply.
- `min_time`: a violation counts only when it lasts longer without a break. At an operating
  point (`.op`) it counts at once, because that state lasts.
- Names are unique among the limits [E0013], effects are fixed words [E0007].
- Needs `format_version = "0.2"` [E0003].

### 6.3 Driving quantities (`[[drives]]`)

A drive is an input of the part that is no pin: irradiance, wind speed, load torque. The netlist
gives its value over time with `.stim`.

```toml
[[drives]]
name = "irradiance"
unit = "W/m2"
default = 1000                      # without .stim
min = 0
max = 1500
description = "On the module plane" # optional
```

| Key | Type | Rule |
|---|---|---|
| `name` | string | required, `^[a-z][a-z0-9_]*$` [E0012]; unique among drives, parameters, signals and all other names of expressions [E0013] |
| `unit` | string | required, from the list in 5.3 [E0030] |
| `default` | number or quantity string | required, inside of `min` and `max` [E0033] |
| `min`, `max` | number or quantity string | optional; `min` not above `max` [E0034] |
| `description` | string | optional |

- Every expression of the part can read the name, as that of a signal. The value is in `unit`.
- A value outside of `min` and `max` is clamped to the limit. The run counts the time points and ends
  with `W0260`.
- Element values that are fixed for the run (9.2) cannot depend on a drive.
- Needs `format_version = "0.2"` [E0003].

**Stimulus modes.** `.stim <instance> <drive> <mode> <arguments>`; one line per drive. Times are in s,
values in the unit of the drive.

| Mode | Arguments | Value |
|---|---|---|
| `constant` | `<v>` | `v` |
| `steps` | `<t0>:<v0> <t1>:<v1> ...` | `v_k` from `t_k` to `t_k+1`; `default` before `t0` |
| `ramp` | `<v_from> <v_to> <t_start> <t_end>` | `v_from` until `t_start`, straight line, `v_to` from `t_end` on |
| `pwl` | `file=<csv> [col=<name>]` | straight lines through the points of a measurement file (section 19); the first and the last value hold outside |
| `sine` | `<offset> <amplitude> <freq_Hz> [phase_deg]` | `offset + amplitude * sin(2 pi freq t + phase)` |
| `profile` | `<name>` | `profiles/<name>.csv` of the library, as `pwl` |
| `random` | `<mean> <sigma> <bandwidth_Hz> seed=<n>` | band-limited noise; the same seed gives the same series |

- The corners of `steps`, `ramp` and `pwl` are time steps of the solver. A step takes at most 1 ns
  (above 100 s: 1e-11 of the time) and ends at its time.
- Errors: the file is missing [E0264], another quantity than the drive [E0265], `random` without seed
  [E0266], unknown drive [E0267], unknown mode [E0268], times that do not increase [E0269], wrong
  arguments [E0270], unknown instance [E0271], two lines for one drive [E0272]; files: section 19.
- Files of `pwl` and `profile` need a column of the same quantity as the drive; the unit is converted.
- A profile is a measurement file with the lines `# SPDX-License-Identifier:` and `# Source:`. The same
  name in two of the given libraries is an error. `lohuwika-libcheck merge` does not copy profiles.

### 6.4 Reference layout (`[reference_layout]`)

Where the manufacturer of the IC places the capacitors around it. `lohuwika layout decoupling --reference`
compares a board with it ([docs/api/layout.md](../docs/api/layout.md#hot-loops-and-reference-layout-lohuwika101)).
The simulation does not use it.

```toml
[reference_layout.source]         # the example shows the form, not a real part
title = "Application note of the manufacturer"
revision = "rev. A"
section = "section 8"

[[reference_layout.roles]]
role = "vin"                      # name for the config of the board
pin = "1"                         # supply pad in the footprint of the IC
offset_mm = [-7.0, 0.0]           # capacitor from the IC
rotation_deg = 270                # optional
max_distance_mm = 1.0             # largest deviation of a board
```

| Key | Rule |
|---|---|
| `source` | `title`, `revision` and `section`, all required and not empty [E0020] |
| `role` | lower-case name [E0012], unique in the part [E0013] |
| `pin` | number of a pad as in the footprint, a string. It need not be the name of a pin of the model |
| `offset_mm` | `[x, y]` in mm from the origin of the footprint of the IC to the origin of the footprint of the capacitor, as in the KiCad footprint editor: IC on the front and not turned, x right, y down [E0006] |
| `rotation_deg` | rotation of the capacitor while the IC is not turned, counter-clockwise as in KiCad |
| `max_distance_mm` | positive [E0033] |

- Write only facts of your own reading: distances, order, sides, which capacitor at which pin. Never copy a
  figure, a layout file or a text of the manufacturer.
- At least one role [E0005]. Needs `format_version = "0.2"` [E0003].

## 7. Parameters

```toml
[[parameters]]
name = "capacitance"             # required, ^[a-z][a-z0-9_]*$
type = "real"                    # required: real, integer, boolean, string, enum
unit = "F"                       # required for real and integer
default = "100 nF"               # required
min = "1 pF"                     # optional, real and integer
max = "10 mF"                    # optional, real and integer
adjustable = true                # optional, default true
choices = ["x7r", "c0g"]         # required for enum, not allowed otherwise
tolerance = { relative = 0.1, distribution = "normal", sigma = 3 }
feature = "esr"                  # optional, parameter only used with this feature
description = "Nominal capacitance"
```

- Names follow `^[a-z][a-z0-9_]*$` and must not be a reserved word (built-in
  variable or function name, section 15) [E0012]; unique [E0013].
- `default`, `min`, `max` are values (section 5) and must fit the type:
  integers for `integer`, `true`/`false` for `boolean`, one of `choices` for
  `enum` [E0006, E0007]. Expressions are not allowed in `default`, `min` and
  `max`.
- Expressions read an `enum` as the place of its word in `choices`, from 0. With the list above, `1` stands
  for `c0g`. `true` is 1 and `false` is 0. A `string` cannot be read (LoHuWiKa#017).
- `default` must lie within `min`/`max` [E0033]; `min` ≤ `max` [E0034].
- `adjustable = false` marks a parameter that describes the part and must not
  be changed per instance (for example a fixed internal reference voltage). An
  instance or test that sets it is [E0050].
- `tolerance` describes manufacturing spread for Monte Carlo analysis
  (roadmap stage 3). Exactly one of `relative` (fraction, `0.05` = 5 %) or
  `absolute` (value in the parameter unit) [E0072]; non-negative [E0035].
  `distribution`: `uniform` (default) or `normal`; for `normal`, `sigma`
  (default 3) states how many standard deviations the tolerance covers
  [E0035]. Only `real` and `integer` parameters may have a tolerance
  [E0035].

## 8. Features

Features are optional behaviours. They are switched per part (`default`) and
per instance (section 17).

```toml
[[features]]
name = "esr"                      # required, ^[a-z][a-z0-9_]*$
description = "Series resistance" # required
default = false                   # optional, default false
requires = []                     # optional, other features
```

Common names, to be used where they fit: `thermal` (self-heating and
temperature dependence), `parasitics` (package capacitance and inductance),
`noise` (noise sources), `esr`, `esl`, `inrush`, `saturation`.

- Elements, outputs, branches and parameters may carry `feature = "name"`.
  They are only part of the model when the feature is enabled.
- A disabled two-terminal element is removed (`when_disabled = "open"`,
  default) or replaced by a connection between its nodes
  (`when_disabled = "short"`, for series parasitics such as ESR) [E0042 if
  the element has not exactly two nodes]. The same holds for an element with `part`, with `nodes` as
  an array or as a table.
- References to undefined features are errors [E0060]. `requires` must not
  form a cycle [E0061]. Enabling a feature enables everything it requires.

## 9. Models

The `[model]` table has a `kind`:

| `kind` | Use | Required keys | Optional keys |
|---|---|---|---|
| `primitive` | one built-in element | `element`, `nodes` | `params`, `polarity` |
| `subcircuit` | network of elements and other parts | `elements` | `internal_nodes`, `signals` |
| `behavioral` | outputs given by expressions | `outputs` | `internal_nodes`, `elements`, `signals` |
| `load` | consumer, section 10 | `branches` | `internal_nodes`, `elements`, `signals`, `outputs`, `state_machine` |
| `noise_source` | interference generator, section 12 | `noise` | none |

A key not allowed for the kind is [E0004].

### 9.1 Nodes

Nodes inside a model are: the part's pin names, the names in
`internal_nodes` (`^[A-Za-z0-9_]+$`, unique, not equal to a pin name
[E0013]), and `0`, the global simulation ground. Any other node name is
[E0040].

### 9.2 Primitive elements

| `element` | Nodes (in order) | Parameters (required in bold) |
|---|---|---|
| `R` resistor | `p n` | **`r`** (Ohm), `tc1` (1/K), `tc2` (1/K^2) |
| `C` capacitor | `p n` | **`c`** (F), `ic` (V) |
| `L` inductor | `p n` | **`l`** (H), `ic` (A) |
| `D` diode | `a k` | `is` (A), `n`, `rs` (Ohm), `bv` (V), `ibv` (A), `nbv`, `cjo` (F), `vj` (V), `m`, `tt` (s), `eg` (V), `xti` |
| `Q` bipolar transistor | `c b e` | `is` (A), `bf`, `br`, `nf`, `nr`, `vaf` (V), `var` (V), `ikf` (A), `ikr` (A), `ise` (A), `ne`, `rb` (Ohm), `re` (Ohm), `rc` (Ohm), `cje` (F), `vje` (V), `mje`, `cjc` (F), `vjc` (V), `mjc`, `tf` (s), `tr` (s) |
| `M` MOSFET (level 1) | `d g s` or `d g s b` | `vto` (V), `kp` (A/V^2), `lambda` (1/V), `gamma` (sqrt(V)), `phi` (V), `rd` (Ohm), `rs` (Ohm), `cgso` (F), `cgdo` (F), `cbd` (F), `cbs` (F), `w` (m), `l` (m), `is` (A) |
| `SW` voltage-controlled switch | `p n cp cn` | `ron` (Ohm), `roff` (Ohm), `vt` (V), `vh` (V) |
| `V` voltage source | `p n` | `dc` (V) |
| `I` current source (flows from `p` through the source to `n`) | `p n` | `dc` (A) |
| `E` voltage-controlled voltage source | `p n cp cn` | **`gain`** |
| `G` voltage-controlled current source | `p n cp cn` | **`gm`** (S) |
| `B` behavioral source (only in `elements`) | `p n` | none; uses `source` and `expr` |
| `charge` charge element (only in `elements`) | `p n` | none; uses `q` |

`Q` and `M` require `polarity`: `npn`/`pnp` for `Q`, `nmos`/`pmos` for `M`
[E0005, E0007]. Parameter names are lower case as listed; an unknown name is
[E0070] (with suggestion), a missing required one [E0071]. A wrong number of
nodes is [E0042]. Parameter values may be expressions; units of quantity
strings are checked against the table [E0031]. Parameters not given take the
usual SPICE defaults. Values are for 27 degC; `R`, `D` and `M` follow the circuit
temperature, unless the part has a drive in `degC`
([docs/api/temperature.md](../docs/api/temperature.md)).
For `D`, the breakdown emission coefficient `nbv` defaults to `n`, as in ngspice;
`nbv` <= 0 stops the run with `E0545 diode <item>: nbv must be > 0`.

```toml
[model]
kind = "primitive"
element = "D"
nodes = ["a", "k"]
params = { is = "{i_s}", n = "{n_ideality}", rs = "{r_series}" }
```

### 9.3 Elements (`[[model.elements]]`)

Used by `subcircuit`, `behavioral` and `load`:

| Key | Type | Meaning |
|---|---|---|
| `name` | string | required, `^[A-Za-z][A-Za-z0-9_]*$`, unique in the part [E0012, E0013] |
| `type` | string | a primitive element letter from 9.2 (exclusive with `part`) [E0072] |
| `part` | string | id of another library part (exclusive with `type`) [E0073] |
| `nodes` | array or table | array: nodes in element/pin order; table (only with `part`): pin name to node |
| `params` | table | element parameters (with `type`) or instance parameters (with `part`) [E0070, E0075]. The value has the type and unit of the parameter [E0006, E0031]: `true` and `false` only for a boolean parameter, a word without braces for a `string` or `enum` parameter. The word of an `enum` is one of its `choices`, case does not count [E0007]. A fixed number lies within `min` and `max` [E0033] |
| `features` | table | only with `part`: feature switches of the instance, `{ thermal = true }` [E0060] |
| `polarity` | string | for `Q` and `M` |
| `source` | string | for `B`: `voltage` or `current` |
| `expr` | string | for `B`: expression |
| `q` | string | for `charge`: the charge in C, an expression of `V()` and parameters [E0501] |
| `feature` | string | element only present when the feature is enabled |
| `when_disabled` | string | `open` (default) or `short` |

A part must not contain itself, directly or through other parts [E0074]. An
instance of another part must connect all of its pins [E0042]; pins not
listed in a table-form `nodes` are an error, so that nothing is left open by
accident.

A `charge` element (LoHuWiKa#216) carries the current `dq/dt` from `p` through the element to
`n`. The engine integrates the charge itself, not `C(v) dv/dt`: over any run the current moves
exactly `q(end) - q(start)`, also when `q` is nonlinear. Use it for voltage-dependent
capacitances, such as the gate-drain charge of a power MOSFET. `q` may read `V()` of any node of
the part, `I()` and `time`; a constant `q` carries no current. In the operating point the element
is open. Without `q` the element is [E0501]. `params`, `source` and `expr` are not allowed with
it [E0004]. Note that `^` is `abs(x)^y` as in ngspice; write `v * v * v` or `pwr(v, 3)` for an odd
power.

```toml
[[model.elements]]
name = "Qgd"
type = "charge"
nodes = ["d", "g"]
q = "cgd0 * v0 * atan(V(d, g) / v0)"
```

### 9.4 Signals (`[[model.signals]]`)

Named internal quantities, usable in all expressions of the part:

| Key | Type | Meaning |
|---|---|---|
| `name` | string | required, `^[a-z][a-z0-9_]*$` |
| `expr` | string | required, expression |
| `tau` | value (s) | optional first-order low-pass time constant applied to the result |
| `min`, `max` | value (unit of the signal) | optional limits of the low-pass state, only with `tau` [E0004, E0034]; expressions may use `V()` and `I()` |
| `unit` | string | optional, documentation and checking of the unit name [E0030] |
| `description` | string | optional |

Example: the duty cycle of a PWM input, `expr = "V(pwm, gnd) > 1.4 ? 100 : 0"`,
`tau = "5 ms"`.

`min` and `max` (needs `format_version = "0.2"` [E0003]) limit the state, not the target: the signal
follows `tau dx/dt = expr - x` between the limits, stops at a limit and leaves it at once when `expr`
comes back inside. `limit()` after the low-pass does not do that: the state runs on behind the limit
and has to come back first (wind-up). The signal is never outside the limits. In the operating point
it is `expr` between the limits. The limits are computed at every step. While `min` is above `max`,
both count as their middle; constant limits in this order are an error [E0034, E0211].

```toml
[[model.signals]]
name = "v_int"
expr = "a_ol * V(inp, inn)"
tau = "16 ms"
min = "{V(vneg) + 1}"
max = "{V(vpos) - 1}"
unit = "V"
```

### 9.5 Outputs (`[[model.outputs]]`)

Used by `behavioral` and `load`:

| Key | Type | Meaning |
|---|---|---|
| `name` | string | required |
| `source` | string | required: `voltage`, `current`, `switch` |
| `nodes` | array of 2 node names | required; for `voltage` the first is positive, for `current` the current flows from the first node through the source to the second, for `switch` the switch connects the two |
| `expr` | string | required; for `switch` a condition (non-zero means closed) |
| `r_out` | value (Ohm) | `voltage` only: series output resistance |
| `ron`, `roff` | value (Ohm) | `switch` only, defaults 1 Ohm and 1 GOhm |
| `feature` | string | optional |

### 9.6 Register models (`[registers]`)

```toml
[registers]
model = "power_monitor_20bit"    # required, built-in model
shunt = ["inp", "inn"]           # required, nodes of IN+ and IN-
bus = ["vbus", "gnd"]            # required, nodes of VBUS and GND
manufacturer_id = 0x5449         # required, content of the register, 0 to 65535
device_id = 0x2281               # required, content of the register, 0 to 65535

[registers.spi]                  # optional, SPI slave
nodes = ["cs", "sclk", "sdi", "sdo"]  # required, in this order
supply = "vs"                    # required, node with the voltage of SDO for a 1
v_low = "0.4 V"                  # required, highest input voltage of a 0, against GND
v_high = "1.2 V"                 # required, lowest input voltage of a 1, against GND
f_max = "10 MHz"                 # required, highest clock; above it a run gives a notice
r_out = "{r_sdo}"                # required, output resistance of SDO

[registers.i2c]                  # optional, I2C slave; not together with [registers.spi]
nodes = ["scl", "sda", "a0", "a1"]    # required, in this order
v_low = "0.4 V"                  # required, highest input voltage of a 0, against GND
v_high = "1.2 V"                 # required, lowest input voltage of a 1, against GND
f_max = "400 kHz"                # required, highest clock
t_low = "1300 ns"                # required, shortest low time of SCL
t_high = "600 ns"                # required, shortest high time of SCL
t_hd_sta = "100 ns"              # required, START to falling SCL
t_su_sta = "100 ns"              # required, rising SCL to repeated START
t_su_sto = "100 ns"              # required, rising SCL to STOP
t_buf = "600 ns"                 # required, STOP to START
t_hd_dat = "10 ns"               # required, falling SCL to change of SDA
t_su_dat = "100 ns"              # required, change of SDA to rising SCL
t_out = "100 ns"                 # required, falling SCL to change of SDA by the part
r_on = "{r_sda}"                 # required, resistance from SDA to GND while it is low

[registers.alert]                # optional, open-drain pin ALERT
node = "alert"                   # required
r_on = "{r_alert}"               # required, resistance to GND while it is low
```

- A model built into the engine that measures voltages and keeps registers as the chip does.
  Its inputs load no node: currents are part of `[model]`.
- `power_monitor_20bit` [E0007]: compatible with INA228 and INA229. Registers, their reading
  and writing, and what is assumed: [docs/api/power-monitor.md](../docs/api/power-monitor.md).
- `[registers.spi]`, `[registers.alert]` (LoHuWiKa#099) and `[registers.i2c]` (LoHuWiKa#238) are
  optional. They give the model pins. `spi` and `i2c` together are [E0004].
- Nodes as in section 9.1 [E0040, E0042]. An ID outside of 16 bits is [E0033].
- `v_low` must be below `v_high` [E0034]; `f_max`, `r_out`, `r_on` and all times must be positive
  [E0033]; `t_out` must not be below `t_hd_dat` [E0034].
- A master that breaks a limit of `[registers.i2c]` gets a notice in a run, and the transfer is ignored.
- Needs `format_version = "0.2"` [E0003].

## 10. Loads

A load describes a consumer: something that draws current from its supply
pins, possibly depending on time, inputs and an internal protocol.

```toml
[model]
kind = "load"

[[model.branches]]
name = "supply"
nodes = ["vdd", "gnd"]      # current flows from the first node into the load and out of the second
quantity = "current"        # current (A), resistance (Ohm) or power (W); default current
mode = "fixed"              # fixed, curve, formula, state_machine
value = "{i_idle}"
```

| `mode` | Required keys | Meaning |
|---|---|---|
| `fixed` | `value` | constant value (a value, may be an expression of parameters) |
| `curve` | `curve`, `input` | look up curve `curve` (section 13) at `x = input` |
| `formula` | `expr` | any expression, re-evaluated at every time step |
| `state_machine` | none (`value` optional as fallback) | each state of `[model.state_machine]` sets the value in its `values` table |

Optional keys of a branch: `feature`, `description`, `v_min` (value in V,
only for `quantity = "power"`: below this voltage the load behaves as a
resistor `v_min^2 / P` so that start-up converges; default `0.5 V`).

A load may also contain `elements` (for example the rail resistance of an LED
strip), `signals`, `outputs` (for example a tachometer output) and a
`state_machine`. A branch with `mode = "state_machine"` needs
`[model.state_machine]` [E0005]. A key that belongs to another mode is
[E0004]. A `curve` name that is not defined is [E0094].

## 11. State machines

A state machine describes digital behaviour: protocol decoding, conversion
phases, timing. It is evaluated by the engine as an event-driven process
next to the analog solution (section 16).

```toml
[model.state_machine]
initial = "idle"

[[model.state_machine.variables]]
name = "bit_count"
init = 0

[[model.state_machine.inputs]]
name = "din"                       # logic input usable in expressions (0 or 1)
expr = "V(din, gnd)"               # analog quantity that is compared
high = "{0.7 * v_supply}"          # rising threshold
low = "{0.3 * v_supply}"           # falling threshold (hysteresis)

[[model.state_machine.states]]
name = "idle"
values = { supply = "{i_quiescent}" }  # branch values while in this state
on_enter = ["bit_count = 0"]

[[model.state_machine.states]]
name = "high"

[[model.state_machine.transitions]]
from = "idle"                     # state name or "*" for every state
to = "high"
on = "rising(din)"                # event: rising(input) or falling(input)
```

Keys:

- `initial` (required): name of the start state [E0100].
- `variables`: `name` (`^[a-z][a-z0-9_]*$`), `init` (number, required),
  `description`. Variables are real numbers.
- `inputs`: `name`, `expr` (required), `high` and `low` (required values;
  `low` ≤ `high` is not checked when expressions are used).
- `states`: `name` (required, unique [E0013]), `values` (table: branch or
  output name to value [E0103]), `on_enter` and `on_exit` (arrays of
  actions), `final` (boolean, default false), `description`.
- `transitions`: `from`, `to` (required, state names or `"*"` for `from`
  [E0100]), and at least one trigger [E0072]:
  - `on`: an event `rising(x)` or `falling(x)` of an input `x`;
  - `after`: a value in seconds, the transition fires when the machine has
    been in the `from` state for this time;
  - `when`: a condition, checked at every accepted time step.
  When several triggers are given, all must hold (`on` and `when`: the
  condition is checked at the event; `after` and `when`: the condition is
  checked once the time has passed). Optional `guard` (condition, same as
  adding it to `when`), `actions` (array), `priority` (integer, higher first;
  default 0; among equal priorities the first listed wins).
- Actions are assignments `variable = expression`; the target must be a
  declared variable [E0081].
- In state machine expressions the following are also available: variables,
  input names (logic value 0 or 1), `time_in_state` (seconds),
  `in_state(name)` (1 if the machine is in that state).

Checks: every state must be reachable from `initial` [E0101]; a state with no
outgoing transition that is not marked `final = true` is a warning [W0102].

## 12. Noise and interference sources

```toml
[model]
kind = "noise_source"

[model.noise]
type = "ripple"            # white, pink, burst, ripple, esd
output = "voltage"         # voltage or current
nodes = ["p", "n"]
amplitude = "{amplitude}"
frequency = "{frequency}"
shape = "full_wave"
```

| `type` | Required keys | Optional keys | Meaning |
|---|---|---|---|
| `white` | `density`, `bandwidth` | `seed` | Gaussian white noise, spectral density in V/sqrt(Hz) or A/sqrt(Hz), band-limited |
| `pink` | `density`, `f_min`, `f_max` | `seed` | 1/f noise; `density` at 1 Hz |
| `burst` | `amplitude`, `rate`, `duration` | `seed`, `rise_time` | Random telegraph noise: steps of `amplitude`, mean `rate` events per second, mean `duration` |
| `ripple` | `amplitude`, `frequency` | `shape`, `offset`, `phase` | Periodic supply ripple; `shape`: `sine` (default), `triangle`, `sawtooth`, `full_wave`, `half_wave` |
| `esd` | `peak`, `rise_time`, `decay_time` | `delay`, `interval`, `count` | Double-exponential pulse similar in shape to ESD test pulses, repeated every `interval`, `count` times (default 1) |

Waveforms start at time 0 at phase 0: `sine` at the offset, rising; `triangle`
at the offset, rising, reaching `offset + amplitude` after a quarter period;
`sawtooth` rising from `offset - amplitude`; `full_wave` and `half_wave` are
rectified sines between `offset` and `offset + amplitude`; `frequency` is the
one of the sine. `phase` (rad) shifts the start. A sawtooth falls in the last
0.1 % of its period. Burst noise starts at 0 and switches between 0 and
`amplitude`; both times are exponentially distributed, `duration` counts at
half of the height and must be shorter than `1 / rate`. Every burst reaches
`amplitude` and every gap reaches 0, so no time is shorter than `rise_time`. The
next times give back what such a time gets more: the mean values stay as given.
`rise_time` must be shorter than `duration` and than the mean gap
`1 / rate - duration` (E0211). Default of `rise_time`: 1 % of `duration`, at most
1 us and at most half of the mean gap.

The power of pink noise falls with 1/f between `f_min` and `f_max` and is half
of that at these two frequencies. White noise ends at `bandwidth` within about
10 %. For `esd`, `rise_time` is the time from 10 % to 90 %, `decay_time` the
time constant of the tail; it must be longer than `rise_time`. `interval` is
required for `count` above 1 and not shorter than `decay_time`.

All required keys of the chosen type are [E0005] when missing; keys of other
types are [E0004]. `seed` is an integer; the same seed gives the same
waveform, also in two instances of one part. The engine needs a `seed` for
`white`, `pink` and `burst` (E0232). Values may be expressions of parameters.

Noise sources are parts like any other: they have pins, parameters and
tests, and can be placed in a circuit, or used inside a subcircuit as an
element (`part = "generic_noise_ripple"`).

## 13. Curves and CSV data files

### 13.1 Declaring a curve

```toml
[[curves]]
name = "current_vs_duty"                    # ^[a-z][a-z0-9_]*$
file = "data/generic_fan_4pin_current.csv"  # relative to this part file
x = "duty"                                  # column name in the file
y = "current"                               # column name in the file
x_unit = "%"
y_unit = "A"
interpolation = "linear"                    # linear, step, cubic (default linear)
extrapolation = "clamp"                     # clamp, linear, zero, error (default clamp)
description = "Supply current against PWM duty cycle"
```

- `file` is relative to the part file, uses `/`, and must stay inside the
  directory of the part file (no absolute paths, no `..`) [E0095]. It must
  exist [E0090].
- `x_unit` and `y_unit` must match the unit row of the file [E0031] and be
  known units [E0030]. `x` and `y` must be column names of the file [E0093].
- A curve can be used as a function in expressions: `current_vs_duty(duty)`,
  and by load branches with `mode = "curve"`.

### 13.2 Interpolation and extrapolation

| `interpolation` | Between two points |
|---|---|
| `linear` | straight line |
| `step` | value of the left point (zero-order hold) |
| `cubic` | monotone cubic (Fritsch-Carlson), no overshoot between points |

| `extrapolation` | Outside the x range |
|---|---|
| `clamp` | value at the nearest end point |
| `linear` | continue the first or last segment |
| `zero` | 0 |
| `error` | the simulation stops with an error |

### 13.3 CSV format

```
# SPDX-License-Identifier: CC-BY-4.0
# Source: author estimate for a typical 120 mm fan, see part file
duty,current,speed
%,A,rpm
0,0.03,600
50,0.09,1300
100,0.20,2200
```

- UTF-8, comma separated, `.` as decimal separator, no quotes.
- Lines starting with `#` are comments; empty lines are ignored. Start the
  file with `# SPDX-License-Identifier: CC-BY-4.0`.
- A comment line `# Source: <text>` names the source of the data. A curve
  file without it, or with an empty text, is a warning [W0096], once per file.
- First non-comment line: column names (`^[a-z][a-z0-9_]*$`). Second: units,
  one per column, from the unit list (section 5.3).
- Then data rows: plain numbers (no prefixes, no units), the same number of
  cells as the header.
- The first column is the x axis; it must be strictly increasing [E0092].
  When a curve uses another column as `x`, that column must be strictly
  increasing too.
- At least two data rows.
- Any other format problem is [E0091], with line and column. A byte that is not
  UTF-8 is one too, also in a comment.

### 13.4 Inductor data (`[inductor]`)

Optional top-level table of inductor parts (LoHuWiKa#109). It describes how the
construction differs: saturation, coupling, bead impedance, spiral geometry
and the stray field. The `[model]` stays the electrical model. The engine
applies `coupling`, `l_vs_current` and the bead tables to its elements, see below; the
other keys have no effect in a simulation. Tables are arrays of `[x, y]`
pairs; each value is a number in the SI unit or a quantity string. x must not
be negative (`z_vs_frequency`: positive, the engine interpolates log-log [E0033])
and strictly increasing [E0092], y positive [E0033].

| Key | Type | Meaning |
|---|---|---|
| `construction` | string, required | `drum_unshielded`, `drum_shielded`, `toroid`, `gapped_ferrite`, `pot_core`, `coupled`, `thin_film_chip`, `multilayer_chip`, `ferrite_bead`, `pcb_spiral` [E0007] |
| `rated_current` | quantity `A` | rated current, positive |
| `l_vs_current` | pairs `[A, H]` | incremental inductance over DC current; must not rise with current [E1370]. Above the last point the engine uses the last value and notes it once. |
| `coupling` | number | `coupled` only, required there: k = M / sqrt(L1 L2), sign by dot convention (negative = inverse coupling); \|k\| < 1 [E1371] |
| `z_vs_frequency` | pairs `[Hz, Ohm]` | `ferrite_bead` only, required there: impedance magnitude at 0 A; frequencies above 0 Hz [E0033] |
| `z_vs_current` | pairs `[A, Ohm]` | `ferrite_bead` only: impedance at `z_reference_frequency` over DC current (DC-bias derating) |
| `z_reference_frequency` | quantity `Hz` | `ferrite_bead` only, required with `z_vs_current` |
| `turns`, `inner_diameter`, `outer_diameter`, `trace_width` | number, quantities `m` | `pcb_spiral` only, required there; outer diameter must be larger than inner [E1372]. Inductance from the modified Wheeler formula |
| `spiral_shape` | string | `pcb_spiral` only: `square` (default), `hexagonal`, `octagonal` |
| `ground_plane_distance` | quantity `m` | `pcb_spiral` only: distance to a ground plane below (lowers the coupling, LoHuWiKa#110) |
| `stray_dipole` | quantity `m^2` | stray-field dipole moment per ampere (A*m^2 per A), not negative; for LoHuWiKa#110 |
| `stray_axis` | string | axis of the dipole in the part frame: `x`, `y`, `z` (z = normal to the board) |
| `gap_position` | string | `center_leg`, `outer_leg`, `none` |
| `gap_width_mm` | number | air gap in mm, not negative [E0033] |
| `winding_return` | string | `toroid` only: `top` or `outside` (return wire of a single-layer winding) |
| `winding_return_radius` | quantity `m` | `toroid` only, optional: radius of the return wire around the ring, positive; needs `winding_return` and `stray_dipole` [E0005]. `lohuwika layout stray` then takes the winding and the return as two rings (LoHuWiKa#290) |

A key of another construction is [E0004]; a key a construction needs is
missing: [E0005].

**From `coupling` to the circuit** (LoHuWiKa#287). The windings of a `coupled` part are the elements of
type `L` in `[model]`. There must be exactly two of them, whatever their names; elements inside of
nested parts do not count [E1371].

- The first node of each `L` element is the dotted end.
- The engine adds `M = k sqrt(L1 L2)`, with the inductances of the instance, in every analysis.
  `coupling = 0` means no coupling.
- Instances are never coupled with each other.
- A winding whose `feature` is off is not there. Then `coupling` has no effect and the engine warns.

**From the tables to the circuit** (LoHuWiKa#316):

| Table | `.tran`, `--shoot`, `lohuwika test`, `library-test` | `.ac`, `.loop`, `.noise` | `.pz` | `.op`, `.dc` |
|---|---|---|---|---|
| `l_vs_current` | L(I) at every time | L at the operating point | L at the operating point | not needed: an inductor is a short |
| `z_vs_frequency`, `z_vs_current` | no effect, warning: the plain elements count | \|Z\| of the tables at the operating point | no effect, warning: the plain elements count | not needed |

- `l_vs_current` belongs to the element of type `L` in `[model]`; elements inside of nested parts do not
  count. With `coupling = 0`, or with one winding switched off, it counts for each winding. A part with no or
  with several `L` elements that are not `coupled` gets a warning. A single `L` that its `feature` switches off needs no table.
- The table counts for the magnitude of the current. The flux is its integral, so a closed current cycle
  takes no energy.
- The value `l` of the element, with the parameters of the instance, is the inductance at 0 A. The
  table gives the shape: `L(I) = l * table(I) / table(first point)`.
- With `coupling` not 0 the table is that of the first `L` element with the other winding open (LoHuWiKa#328). With its flux
  `phi`, `s` the sign of `k` and `n = sqrt(L2 / L1)`: `phi1 = (1 - |k|) phi(i1) + |k| phi(i1 + s n i2)` and
  `phi2 = n (1 - |k|) phi(n i2) + s n |k| phi(i1 + s n i2)`. At small currents that is `M = k sqrt(L1 L2)`. Reason and limits:
  [inductors.md](../docs/parts/inductors.md#coupled-windings-that-saturate).
- The bead tables need one `L` and one `R` parallel to it in `[model]`, else the engine warns. The
  impedance of both gets the same factor, so that with the default parameters its magnitude is
  `z_vs_frequency(f) * z_vs_current(I) / z_vs_current(first point)`. The phase stays that of `L` and `R`,
  because the tables have none. Other elements, for example the DC resistance, come on top. Other
  parameters of the instance change the impedance as they change that of `L` parallel to `R`. Below
  the first and above the last frequency the factor of that point holds.
- When a part has bead tables, `.ac`, `.loop` and `.noise` use them and not its `l_vs_current`, with a warning:
  `z_vs_current` has the effect of the current already. `.pz` uses `l_vs_current`.
- A current above the last point of `l_vs_current` or `z_vs_current` gives one notice per inductor or bead, and one for the common flux
  of coupled windings.
- Each warning names the instance. `library-test` does not print warnings.

```toml
[inductor]
construction = "gapped_ferrite"
rated_current = "2 A"
l_vs_current = [["0 A", "10 uH"], ["2 A", "9.5 uH"], ["3 A", "6 uH"]]
gap_position = "center_leg"
gap_width_mm = 0.3
```

### 13.5 Supply current (`[power]`, `[[power_states]]`, `[[peaks]]`)

Optional (LoHuWiKa#106): supply current of a part per power state, and short current peaks.
The engine adds it to the `[model]`. Use: [docs/api/power.md](../docs/api/power.md).

```toml
[power]
nodes = ["vdd", "gnd"]

[[power_states]]
domain = "cpu"
state = "active"
current_a = "10 mA"
clock_scaling_a_per_mhz = 0.0005
clock_hz = "80 MHz"
default = true

[[peaks]]
domain = "radio"
state = "tx"
shape = "burst"
peak_a = 0.25
width_s = "100 us"
repetition_hz = 1000
count = 4
```

| Table | Key | Type | Meaning |
|---|---|---|---|
| `power` | `nodes` | 2 different pin names, required | current flows from the first pin into the part and out of the second [E0040, E0042]. The table is required with one of the others [E0005] |
| `power_states` | `domain`, `state` | string, required | names of the protocol message `power`, 1 to 32 bytes [E0012]; each pair once [E0013] |
| | `current_a` | quantity `A`, required | supply current of this domain, not negative [E0033] |
| | `clock_scaling_a_per_mhz` | number | extra current per MHz of clock, not negative, default 0 |
| | `clock_hz` | quantity `Hz` | clock while no message gives one, positive |
| | `default` | boolean | state at the start; at most one per domain [E0013], else the first one listed |
| | `description` | string | |
| `peaks` | `domain`, `state` | string | state with these peaks [E0100]; both or none [E0005]. None: always there |
| | `shape` | string, required | `triangle`; `pulse` (rise and fall 5 % of the width each); `burst` (`count` triangles in the width) [E0007] |
| | `peak_a` | quantity `A`, required | extra current at the top, positive |
| | `width_s` | quantity `s`, required | length of one peak or burst, at least 1 ns per triangle, not longer than the time between two [E0033] |
| | `repetition_hz` | quantity `Hz` | peaks per second, the first one at the start of the state; without: one |
| | `count` | integer | `burst` only, required there [E0004, E0005]: 1 to 10000 |

Values are facts from the datasheet named in `[part.source]`. A value that is not known stays
out.

### 13.6 Fuses (`[fuse]`)

Optional (LoHuWiKa#038): rated currents of a fuse with the data of its element, and the time windows of
its time-current curve. Use: [docs/parts/fuses.md](../docs/parts/fuses.md).

```toml
[[fuse.ratings]]
rating_a = 25
r_cold = "2.52 mOhm"
c_th = 0.0098
r_th = 63.4

[[fuse.curve]]
multiple = 2.0
t_min = 0.15
t_max = 5
source = "ISO 8820-3 operating times"
```

| Table | Key | Type | Meaning |
|---|---|---|---|
| `fuse.ratings` | `rating_a` | quantity `A`, required | rated current, above 0 [E0922], each once [E0013] |
| | `r_cold` | quantity `Ohm`, required | resistance at 25 degC, positive |
| | `c_th` | quantity `J/K`, required | heat capacity of the element, positive |
| | `r_th` | quantity `K/W`, required | thermal resistance from the element to the surroundings, positive |
| `fuse.curve` | `multiple` | number, required | multiple of `rating_a`, positive |
| | `t_min`, `t_max` | quantity `s` | shortest and longest time to blow; at least one [E0005], `t_min` not above `t_max` [E0034]. Without `t_max` the fuse may hold for ever |
| | `rating_from`, `rating_to` | quantity `A` | the window is only for ratings from and to this value |
| | `source` | string, required | name of the source, no copied text or figure |
| | `assumed` | boolean | the limit is no standard value; for the reader |

- The part needs the parameters `rating_a`, `r_cold`, `c_th`, `r_th`, `t_melt` (degC) and `tempco` (1/K) of type `real` or
  `integer`, with a number as default [E0005]. The default of `rating_a` is one of the rows [E0920].
- **Instance:** the row of `rating_a` gives `r_cold`, `c_th` and `r_th` their values, not the defaults of the
  parameters. Another rating is [E0920], 0 or less is [E0922].
- **Element:** `c_th * dT/dt = I^2 * R(T) - (T - T_ambient) / r_th` with
  `R(T) = r_cold * (1 + tempco * (T - 25 degC))`. It blows at `T = t_melt`.
- **Check of the curve:** a constant current from the cold state, 25 degC. Every rating must be inside of every
  window [E0921]. The check uses the table, not `[model]`: `[[tests]]` show that both agree.
- **Event:** a part with a state machine that has the variables `blown`, `t_blow`, `i_blow` and `temp_blow` gives the
  line `fuse <ref> blew at t = <s> s, I = <A> A, T_element = <degC> °C` at the end of a run.
- `lohuwika-libcheck check --datasheet-points <csv> <part.toml>` fits `r_th` and `c_th` of the default rating to
  own points (columns `multiple_in,t_blow_s`) and prints them. It changes no file. A point that the best fit misses by
  more than a factor of 2 is [E0921].
- Needs `format_version = "0.2"` [E0003].

## 14. Reference tests

Every part should have at least one reference test [W0110]; quality
`datasheet` and `measured` require one [E0022]. Tests describe a small test
bench and the expected result. In format 0.1 the validator checks the
structure; the engine will run them in CI (roadmap stage 2 and 5).

```toml
[[tests]]
name = "forward_voltage"            # required, ^[a-z][a-z0-9_]*$
description = "Datasheet table 3"   # optional
analysis = "op"                     # op, dc, tran
params = { i_s = "1 nA" }           # instance parameter overrides [E0075, E0050], inside of min/max [E0033]
features = { thermal = false }      # instance feature switches [E0060]

[[tests.stimulus]]
name = "i1"
nodes = ["a", "k"]
source = "current"                  # voltage or current
waveform = "dc"                     # dc, pulse, sin, pwl
value = "10 mA"

[[tests.elements]]                  # optional extra test bench elements, same keys as 9.3
name = "Rpull"
type = "R"
nodes = ["dq", "vdd"]
params = { r = "4.7 kOhm" }

[[tests.expect]]
probe = "V(a, k)"
value = "0.7 V"
abs_tol = "0.1 V"
```

- `analysis = "tran"` requires `stop` (value in s); `step` (maximum step) is
  optional. `analysis = "dc"` requires `sweep = { stimulus = "v1", from = 0,
  to = 5, step = 0.1 }`, where `stimulus` names a stimulus [E0113]. A sweep goes upwards: `step` is positive
  [E0033], `from` is not above `to`, and there are at most 100000 steps [E0206].
- Stimulus waveforms and their keys:
  `dc`: `value`;
  `pulse`: `v1`, `v2`, `delay`, `rise`, `fall`, `width`, `period`;
  `sin`: `offset`, `amplitude`, `frequency`, optional `delay`;
  `pwl`: `points = [[t0, y0], [t1, y1], ...]` (numbers in s and in V or A).
- Stimulus and test element nodes are pin names of the part, names of other
  test bench nodes (any `^[A-Za-z0-9_]+$` name used by `tests.elements`), or
  `0`. A pin not connected by any stimulus or test element is left open.
- `expect` has at least one entry [E0005].
- An expectation has a `probe` expression (with `V()` and `I()`), and either
  `value` with optional `at` (time for `tran`, sweep value for `dc`), or
  `min`/`max` (range check over the whole analysis, `min` not above `max`
  [E0034]), or `file` and `column`
  (reference waveform CSV, x column = time or sweep value).
  Tolerance: `abs_tol` and/or `rel_tol` [E0111] (not needed for `min`/`max`).
  For a reference waveform both the value and the time axis are compared
  point by point after interpolation of the simulated result.
- `stim = { x = "steps 0:1 1m:3", y = "profile day_irradiance" }` gives drives (6.3) their stimulus:
  mode and arguments as in `.stim`. Paths of `pwl` are relative to the part file. Format 0.2.
- `file` can be a measurement file (section 19). Then the unit of the column is converted to the unit
  of the probe: V for a single `V(...)`, A for a single `I(...)`, for other probes the key `unit`. A
  column of another quantity is [E0031]. Format 0.2.
- The first column of a measurement file fits the analysis, else [E0273]: the time for `tran`, for `dc`
  the swept value in a unit of the swept source (`v[mV]` for a voltage, `i[A]` for a current), with any
  name. It is converted to s, V or A. A data file (13.3) has no such check: its first column is taken as
  a number in s, V or A.
- `at` must lie inside the analysis range: `0 ≤ at ≤ stop` for `tran`,
  between `from` and the last point of the sweep for `dc` [E0112]. The last point is
  below `to` when `step` does not fit: 0.9 for 0 to 1 in steps of 0.3.
- Units [E0031]: `value`, `min`, `max` and `abs_tol` are in V for a probe that is a single `V(...)`,
  in A for a single `I(...)`; other probes have no known unit, so every unit is accepted. `at` is in s
  for `tran`, for `dc` in the unit of the swept source.

## 15. Expressions

Expressions follow the syntax of SPICE B-source expressions as implemented
by common simulators, restricted to a subset that has the same meaning
everywhere.

### 15.1 Syntax

| Element | Syntax |
|---|---|
| Number | `12`, `1.5`, `2e-3`, `4.7k`, `10meg`; SPICE suffixes `f p n u m k meg g t`, case insensitive. Unit letters after a number (`1kOhm`) are not allowed [E0080]. |
| Identifier | parameter, signal, variable, input or built-in name |
| Operators (low to high precedence) | `c ? a : b`; `\|\|`; `&&`; `==` `!=`; `<` `<=` `>` `>=`; `+` `-`; `*` `/`; unary `-` `+` `!`; `^` or `**` (power, right associative) |
| Grouping | `( )` |
| Call | `name(arg, ...)` |

Logical operators return 1 or 0; any non-zero value counts as true.

In SPICE, `M` and `m` both mean milli, and only `meg` means mega. A number
followed by an upper-case `M` is accepted but warned about [W0083], because
it is a common mistake. Write `1meg` or `1e6`.

### 15.2 Built-in names

| Name | Meaning |
|---|---|
| `time` | simulation time in s |
| `temp` | circuit temperature in degC, default 27 |
| `pi` | 3.14159... |
| `time_in_state` | state machines only: time since the current state was entered |

### 15.3 Functions

| Function | Arguments | Meaning |
|---|---|---|
| `abs sqrt exp ln log log10 sin cos tan asin acos atan sinh cosh tanh floor ceil round sgn` | 1 | as usual; `log` is the natural logarithm, as in SPICE; `asin` and `acos` take an x above 1 as 1 and below -1 as -1 |
| `u(x)` | 1 | unit step: 1 for x > 0, else 0 |
| `ddt(x)` | 1 | time derivative of x; only in `expr` of a `B` element or of an output [E0082] |
| `uramp(x)` | 1 | x for x > 0, else 0 |
| `atan2(y, x)`, `pow(x, y)`, `pwr(x, y)` | 2 | `pwr` is `sgn(x) * abs(x)^y` |
| `min(a, b, ...)`, `max(a, b, ...)` | 2 or more | |
| `limit(x, lo, hi)` | 3 | clamps x |
| `if(c, a, b)` | 3 | same as `c ? a : b` |
| `V(n)`, `V(n1, n2)` | node names | node voltage against ground, or difference |
| `I(x)` | pin or element name | current into pin `x` of this part, or through element `x` (voltage sources, inductors, `B` voltage sources, outputs with `source = "voltage"`). Not for an element with `part` [E0040] |
| `rising(x)`, `falling(x)` | input name | state machines, `on` only: edge events |
| `in_state(s)` | state name | state machines: 1 while in state `s` |
| curve name | 1 | value of the curve at x |

`ddt(x)` (LoHuWiKa#216) is integrated as a charge: the engine adds a helper net with the
charge `x` against ground and 1 Ohm back, so the net is at `dx/dt` V and `x` moves as a charge
does. `B` with `source = "current"` and `expr = "c * ddt(V(p, n))"` is a capacitor `c`. In the
operating point `ddt(x)` is 0. In a netlist expression, outside of a part, `ddt()` stops the run
with `E0500 ddt() is only allowed in part expressions`, exit 1.

Unknown names are [E0081] (with suggestion); unknown functions or a wrong
number of arguments are [E0082]; any other syntax error is [E0080] with the
column of the problem. Node names inside `V()` and `I()` are checked like all
nodes [E0040].

## 16. Mapping to simulation elements

This section describes how the engine (roadmap stage 2 and 3) turns a part
into elements of its circuit matrix. It is informative: it explains intent,
the engine documentation will be the reference.

1. **Instantiation.** An instance gets the part's default parameters,
   overridden by instance values. Parameter expressions are evaluated once at
   the start; values that depend on `time`, `V()` or `I()` are evaluated at
   every step.
2. **Features.** Enabled features are the part defaults plus instance
   switches plus everything they `require`. Elements, outputs, branches and
   parameters of disabled features are removed, or shorted for
   `when_disabled = "short"`.
3. **Primitive.** One element of the engine's built-in set (R, C, L, diode,
   BJT and MOSFET level 1 with SPICE-compatible parameters, switch,
   independent and controlled sources).
4. **Subcircuit.** Flattened into the parent with hierarchical names
   (`X1.R2`, nodes `X1.n1`); `0` stays global ground. Part instances inside
   it are expanded recursively.
5. **Behavioral outputs and `B` elements.** Nonlinear controlled sources whose
   value is the expression; derivatives for the Newton iteration are formed
   automatically. Voltage outputs with `r_out` get a series resistor.
   Switch outputs become a resistor that changes between `ron` and `roff`.
6. **Signals.** Auxiliary unknowns of the circuit; with `tau` a first-order
   filter state is added, held between `min` and `max` if given.
7. **Load branches.** A controlled current source between the branch nodes.
   `quantity = "resistance"` becomes `I = V / R`; `quantity = "power"`
   becomes `I = P / V` above `v_min` and a resistor below.
   `mode = "curve"` uses a table lookup with the declared interpolation.
8. **State machines.** An event-driven process outside the matrix. Threshold
   crossings of inputs and `after` timeouts become time step breakpoints, so
   edges are located exactly. When the state changes, the values of branches
   and outputs change at that breakpoint; the analog solution then continues.
9. **Noise sources.** A time series generated before the run from the seed
   and parameters, applied as an independent source with breakpoints.
10. **Tests.** Each `[[tests]]` entry is turned into a small netlist: the
    part instance, stimulus sources, test elements, and the requested
    analysis; the probes are compared with the expectation and tolerance.

## 17. Using a part in a circuit

A part is an instance in a SPICE netlist (`lohuwika run --library <dir>`,
[docs/api/library.md](../docs/api/library.md)): nodes in the order of `[[pins]]`, values as SPICE
numbers, features as `+name` and `-name`.

```spice
XC12 vcc 0 generic_capacitor capacitance=10u +esr
```

Or a device of the project file `<project>.lohuwika.toml`, format 1.0
([docs/api/project.md](../docs/api/project.md), LoHuWiKa#335). It gives the same card. Nodes are nets of
the netlist (`net:<name>`) or connector pins of the KiCad schematic (`J1.1`); values are in the units
of section 5.

```toml
[[devices]]
name = "C12"
part = "generic_capacitor"
nodes = { p = "net:vcc", n = "net:0" }
params = { capacitance = "10 uF" }
features = { esr = true }
```

## 18. Versioning of this format

- `format_version` is `MAJOR.MINOR`. A validator accepts files of its own
  major version with a minor version up to its own.
- While the major version is 0, any minor version may change keys; the
  validator and this document change together, and `CHANGELOG` entries in
  this file list the changes.

### Changelog

- 0.1 (2026-11-27): first version.
- 0.1 (2026-12-11): optional `[inductor]` table (section 13.4), unit `m^2`,
  codes E1370 to E1372 (LoHuWiKa#109). Additive; old files stay valid.
- 0.1 (2026-12-16): optional `[power]`, `[[power_states]]` and `[[peaks]]` (section 13.5,
  LoHuWiKa#106). Additive; old files stay valid.
- 0.2 (2026-12-22): optional `[ratings]` (section 6.1, LoHuWiKa#070). Additive; files with
  `format_version = "0.1"` stay valid.
- 0.2 (2026-12-22): optional `[[limits]]` (section 6.2, LoHuWiKa#177). Additive.
- 0.2 (2026-12-22): optional `min` and `max` of a signal with `tau` (section 9.4,
  LoHuWiKa#150). Additive.
- 0.2 (2026-12-22): optional `[registers]` (section 9.6, LoHuWiKa#098). Additive.
- 0.2 (2026-12-23): optional `[[drives]]` with the stimulus modes (section 6.3), `stim` in `[[tests]]`,
  `unit` in `[[tests.expect]]` (section 14), measurement files (section 19), units `W/m2`, `m/s` and
  `km/h` (LoHuWiKa#012). Additive.
- 0.2 (2026-12-23): section 13.4 says which elements `coupling` couples (LoHuWiKa#287). No new key. A
  `coupled` part without exactly two `L` elements is now [E1371]; before, its coupling was ignored.
- 0.2 (2026-12-23): optional `[reference_layout]` (section 6.4, LoHuWiKa#101). Additive.
- 0.2 (2026-12-23): two parts are identical only when their data files are too, else [E0123] (section 3). A data
  file that is not UTF-8 is [E0091], also in a comment (sections 13.3, 19; LoHuWiKa#315). No new key.
- 0.2 (2026-12-23): tests that could only fail or checked nothing are errors (section 14, LoHuWiKa#319): wrong units
  in `[[tests.expect]]`, an empty `expect`, `min` above `max`, a sweep without points or with more than 100000, `at` behind the last point
  of a sweep, `params` outside of the limits. No new key.
- 0.2 (2026-12-26): element `type = "charge"` with `q` (section 9.3), function `ddt(x)` (section
  15.3), code E0501 (LoHuWiKa#216). Additive. `ddt` is now a reserved name.
- 0.2 (2026-12-30): optional `[fuse]` (section 13.6), codes E0920 to E0922; `pwl` reads the table of
  `lohuwika layout thermal --csv` (section 19) (LoHuWiKa#038). Additive.
- 0.2 (2026-12-31): `l_vs_current` counts for coupled windings (section 13.4, LoHuWiKa#328). No new key.

## 19. Measurement files

A CSV file with a unit in every column, for `pwl`, `profile` (6.3) and `[[tests.expect]]` (14).

```csv
# Source: own measurement, bench supply
time[ms],speed[rpm],current[mA]
0,0,310
12.5,600,220
```

- UTF-8, else [E0091] in the check of a library; comma as separator, point as decimal sign. Lines that
  start with `#` and empty lines are skipped. The first other line is the header. Rows are counted from 1 after it.
- Every header cell is `name[unit]`. The first column is `time[s]`, `time[ms]` or `time[us]`; only in a
  test with `analysis = "dc"` (14) it is the swept value. Names are unique, upper and lower case are the
  same.
- Units: `V mV A mA W mW W/m2 rad/s rpm N*m mN*m m/s km/h Hz degC K % 1 s ms us`, no others. Values
  become basic SI units: `rpm` rad/s, `km/h` m/s, `degC` K, `%` as a fraction.
- The first column increases strictly. All values are finite numbers.
- A `# Source:` line should say where the data comes from. It is required for shipped profiles.
- The program only reads these files.
- **Board temperatures:** the table of `lohuwika layout thermal --csv` is a measurement file for `pwl` too
  (LoHuWiKa#038): time `t_s`, columns `T(<REF.PAD>)` and `T(<REF>)` in degC. The row `inf` (steady state) is
  left out.

| Code | Text after `measurement '<file>': ` |
|---|---|
| E0260 | `<first column> not strictly increasing at row <n>` |
| E0261 | `unknown unit '<u>' in column '<name>'` |
| E0262 | `row <n> has <a> fields, header has <b>` |
| E0263 | `value not a finite number at row <n>, column '<name>'` |
| E0264 | `measurement '<file>' not found or unreadable` (whole text) |
| E0273 | the header is not as above, there is no row, or the column to take is not clear |
