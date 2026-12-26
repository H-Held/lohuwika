# 335 - Progress

Updated: 2026-12-26 08:10 UTC

## State

- Implementation, tests (`crates/lohuwika-cli/tests/project_sidecar.rs`, 39 tests, C1 to C25),
  example `examples/fan-board`, docs (`docs/api/project.md`, test.md, SPEC 17, TEST_PAIRS, TASKS,
  CHANGELOG) done. Follow-up ticket 336 created on `dev` (e69fff2c).
- C22 checked by hand: `lohuwika test` (text and JSON, durations removed) on all 9 project files of
  `tests/fixtures/test_cmd` and `lohuwika run` of all examples equal to the binary of 523b5920.

## Next step

Affected tests, then merge procedure (merge dev, full run, SUMMARY, archive).

## Decisions and assumptions

- 2026-12-26: one agent, no team. Reason: the parts share one reader and one line generator; a split
  would make three agents edit the same two files.
- 2026-12-26: table name `[[devices]]`; `[[instances]]` is E1500 with a hint.
- 2026-12-26: sidecar lines are netlist lines (`X` card, `.stim`, `.param`, `.step`, `.tol`) added at
  the end of the netlist through a thread-local overlay of `read_spice_file`. Reason: every run path
  (step, mc, cache, parts) reads the netlist by path; the result is the hand-written netlist by
  construction. Lines of a project file count as lines of the netlist file (`.step` include rule).
- 2026-12-26: connector pins from a KiCad netlist export (`kicad_netlist = "<file>.net"`); KiCad net
  name without leading `/`, lower case, must be a netlist node.
- 2026-12-26: device-parameter tolerance is refused (E1545): `.tol` and `--mc` vary netlist R, C, L
  only. Follow-up ticket.
- 2026-12-26: codes E1500 to E1548 for the project file.
- 2026-12-26: format version in `check-project --json` (`project_format`), not in
  `lohuwika --version --json`: that object has a fixed field count (`tests/version.rs`), a change
  there is a test change for no gain.
- 2026-12-26: `lohuwika run <project>` reports problems of the project file itself with key path;
  errors found later (import, `.stim` files, `.tol`) keep the format of `lohuwika run`.

## Rejected approaches

- Writing a temporary netlist with the extra lines: wrong file names in messages, `.stim` paths
  relative to the wrong folder.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
