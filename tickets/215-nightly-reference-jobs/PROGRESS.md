# 215 - Progress

Updated: 2026-12-22 00:00 UTC

## State

- Started. Read rd, eval, engine-golden/README, RUST_MIGRATION, workflows.
- Found: `759ab38` engine still named MSpice (targets `mspice_core`,
  `mspice_cli`, binary `mspice`; libcheck `mspice-libcheck`).
  `engine-golden/gen/CMakeLists.txt` was renamed mechanically (`0e4a59d`) and
  names `lohuwika_core`/`lohuwika_cli`: does not configure against `759ab38`
  as is.

## Next step

- Build C++ CLI (with maths routing) and libcheck from `759ab38` locally, run
  both differential tests, build input lists.

## Decisions and assumptions

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None yet. Planned: input lists of the two differential tests (rd decision).

## Open problems
