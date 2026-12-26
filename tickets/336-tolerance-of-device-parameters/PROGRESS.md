# 336 - Progress

Updated: 2026-12-26 09:01 UTC

## State

- `.tol x<inst>.<param>` in `lohuwika-spice` (`tolerances_with_parts`), runner re-imports per run,
  `lohuwika run` and `check-project` pass the library, sidecar writes `.tol x<device>.<param>`.
- Tests and docs: in work.

## Next step

Tests C1 to C6, docs (tolerance.md, project.md, TEST_PAIRS.md, CHANGELOG, TASKS), TC-336-1 for c14.

## Decisions and assumptions

- 2026-12-26: codes E1065 (unknown parameter), E1066 (not real), E1067 (not adjustable), E1068
  (expression or no number), E1069 (nominal ± percent outside min/max); E1062 also for an unknown
  instance and a missing library. Free codes in E1060 to E1069 next to the other `.tol` codes.
- 2026-12-26: out of min/max: refused before any run (E1069), so uniform and worst-case values are
  always inside; a Gauss draw outside is drawn again (as a non-positive R today). No clamping: a
  clamped value piles up at the limit and changes the distribution silently.
- 2026-12-26: part parameters after the R, C, L columns, in `.tol` line order; streams of netlists
  without part targets unchanged.
- 2026-12-26: sidecar `param = "<device>.<p>"` becomes `.tol x<device>.<p>`; type, adjustable,
  expression and range are checked once, by the `.tol` line. E1545 stays only for a `.param` of
  the netlist (text names device parameters now).

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

- TC-336-1: `project_sidecar::c14_wrong_tolerance` no longer expects E1545 for `strip.length`. Evidence: R2
  (E1545 gone for `real` parameters). Proof: the 335 code fails it on the extra line; the other four
  lines stay exact; `t336_c3`, `t336_c4` check the new path. Comment at the test, TEST_CHANGES.md,
  board, commit trailer.

## Open problems
