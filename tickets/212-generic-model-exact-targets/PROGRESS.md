# 212 - Progress

Updated: 2026-12-22 00:10 UTC

## State

Start. Worktree from `origin/dev` `38b3fe2`. Reading engine: `tau` signal = 1 Ohm || `tau` F
(`crates/lohuwika-spice/src/parts/build.rs`), first step and restart backward Euler, then trapezoid.

## Next step

Netlists, oracle files, `generic_targets.rs`.

## Decisions and assumptions

- 2026-12-22: 082 not merged (status ready). Step-size rule written into
  `crates/lohuwika-cli/tests/oracle/` as rd.md R2 says.
- 2026-12-22: R2 starts from `.tran ... uic`: state 0, DC input = exact step at t = 0, no rise-time term.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
