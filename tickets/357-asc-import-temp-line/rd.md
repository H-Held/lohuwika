# 357 - `import asc` keeps `.temp` as a line

- Status: in-progress
- Difficulty: easy (one directive, tests)
- Task: none
- Requested by: Dennis (2026-12-30)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/357-asc-import-temp-line
- Merge into: dev
- Needs: none
- Related: 072, 218, 326
- Decision: none
- Version impact: Z

## Goal

`lohuwika run` reads `.temp <degC>` since 218. `lohuwika import asc` still turns the line into
`* not supported by lohuwika: .temp 50` with a warning, so the imported circuit runs at 27 degC instead of the
temperature of the schematic.

## Requirements

- R1: `.temp <value>` with one number or one `{expression}` stays a line of the netlist, without a warning. Numbers
  get the form of LoHuWiKa, as in the other directives (`4k7` becomes `4.7k`).
- R2: the imported netlist runs at that temperature: same result as `run --temp <value>`.
- R3: a `.temp` line that `run` does not take stays a comment with the warning: no value, a list of temperatures
  (`.temp 0 25 85`), a word that is no number.
- Positive and negative test for every requirement.

## Edge cases and errors

- Two `.temp` lines in one sheet: both stay, `run` refuses them with E0511, as for a hand-written netlist.
- `.step temp`: still a comment.

## Affected areas

- `crates/lohuwika-spice/src/asc/directive.rs`, `crates/lohuwika-cli/tests/import_asc.rs`, `docs/api/import-asc.md`,
  `CHANGELOG.md`.

## Out of scope

- `.step temp`, `.options temp=`, lists of temperatures, `temp` inside of LTspice expressions.

## Decisions and assumptions

- 2026-12-30: two existing tests name `.temp 50` as an example of a line that `run` does not know. 218 changed that
  fact, so they need a test change entry (TC-357-1).
