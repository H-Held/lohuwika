# 240 - Progress

Updated: 2026-12-26 09:10 UTC

## State

Locked. Design done, implementation starts.

## Next step

`src/post.rs` with the four steps, options in `lib.rs` and the CLI, fixtures, tests.

## Decisions and assumptions

- 2026-12-26: Henry's prototype has no post steps (only PathFinder). Own design, recorded in `docs/api/route.md`.
- 2026-12-26: a post step option skips routing: the steps work on the input board and write `--out`.
- 2026-12-26: KiCad 10.0.9 `kicad-cli` from a local package extract on this machine (no install); used for the KiCad DRC checks via `KICAD_CLI`.

## Ideas

## Rejected approaches

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
