# 283 - An output still replaces an included file, a CSV or a config with the old name

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/283-output-protection-gaps
- Merge into: dev
- Needs: none
- Related: 271, 278
- Decision: none
- Version impact: Z

## Goal

271 promises that no output replaces an input or another output. Three ways are open; each loses a file of the user
with exit code 0:

1. `run --mc` or `.step` with `-o <dir>/`: the run files `<dir>/<run>.csv` replace an included file or a CSV of a part
   library with such a name. Example: `b3.cir` has `.include b3/2.csv`; `lohuwika run b3.cir --mc 2 -o b3/`.
   Cause: `run` calls `.waveform()` before `.netlist()`, and `.waveform` knows only the files given so far.
2. `.fft` lines in included files are not counted: `a.cir` includes `sub.inc` with two `.fft` lines;
   `lohuwika run a.cir -o s-2.csv --fft-out s.csv` writes the second spectrum over the waveform.
3. A config with the old default name (`mspice-layout.toml`, `mspice-mech.toml`) is read but not protected:
   `lohuwika layout dc b.kicad_pcb --loss-out mspice-layout.toml`, `lohuwika mech modal b.kicad_pcb --json mspice-mech.toml`,
   the same code in `route --json`.

## Requirements

- R1: 1. gives exit 2 and `-o: '<file>' is a file the netlist includes` (or `a file of a part library`), nothing written.
- R2: 2. gives exit 2 and `--fft-out and -o write the same file 's-2.csv'`.
- R3: 3. gives exit 2 and `<option>: '<file>' is the config file`.
- R4: Try the outputs that 278 only read: `report --pdf`, `test -o`, `robust --json`. A gap found there is closed too.

## Edge cases and errors

- A folder with files of an earlier run is written again as before.

## Affected areas

- `crates/lohuwika-cli/src/outputs.rs`, `lib.rs`, `layout_cmd.rs`, `mech_cmd.rs`, `route_cmd.rs`; `docs/api/transient.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 278 (B1, B3, B4); a cleanup does not fix bugs.
