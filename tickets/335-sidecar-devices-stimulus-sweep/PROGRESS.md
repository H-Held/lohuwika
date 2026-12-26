# 335 - Progress

Updated: 2026-12-26 06:30 UTC

## State

- Core done, not yet tested: `crates/lohuwika-cli/src/sidecar/` (format 1.0 reader, KiCad netlist pins,
  `check-project`), `lohuwika run <project>`, `lohuwika test` with devices, `stimulus`, device probes,
  `limit_violations`. Reader hook `with_project_lines` in `lohuwika-spice` (netlist/read.rs).
- First manual check: device on nets via sidecar gives the same CSV as the hand-written `X` card and
  `.stim` line.

## Next step

Tests for all eval checks, example project (R12), docs (`docs/api/project.md`, test.md, SPEC 17,
TEST_PAIRS, TASKS, CHANGELOG, VERSION.md).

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

## Rejected approaches

- Writing a temporary netlist with the extra lines: wrong file names in messages, `.stim` paths
  relative to the wrong folder.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
