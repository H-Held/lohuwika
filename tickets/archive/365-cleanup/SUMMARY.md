# 365 - Summary

- Result: 27 tickets reviewed. 8 new tickets (366 to 373), 24 findings fixed, about 160 lines less code, no change of behaviour.
- Merged into: dev. Version impact: none.
- Last complete progress: commit `2e538897`.

## Findings

All findings with file, kind and result: [report](../../../docs/reviews/2026-12-30-365-cleanup.md).

- Bugs, each with its own ticket: `live --mc` and part tolerances (366), options ignored with many runs (367), `.step dec` with very
  many points (368), `import asc` drops `.hb`, `K`, `F` (369), `.hb` with delayed `wifi` or `rfam` (370), fuse inputs (371), board
  thickness 0 (372). Missing tests: 373.
- Refactors: results of the CLI commands, `.step` errors, number texts, import of netlists, lexer, `.ac` of B sources and charges.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-30 | no test is changed or added | Henry plans the test rebuild; missing tests are ticket 373 |
| 2026-12-30 | files that 221, 358 and 359 changed stay as they are, `layout/src/coil/` too | areas of Henry; 362 works in `coil/` |
| 2026-12-30 | faster check in the thermal solver taken back | median 1.645 s before, 1.636 s after: no gain |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `2e538897` (Linux, local) | 4415 passed; 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, run in CI); 25 ignored |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | ok |
| `lohuwika-libcheck check --deny-warnings library/` | exit 0 |
| CI [52856793933](https://github.com/H-Held/lohuwika/actions/runs/52856793933) at `2e538897` | Linux, Windows, cargo deny: success |

The negative tests of the reviewed tickets are part of these runs. They are unchanged, so codes and messages are the same (C4).

## Test changes

None.

## Skipped files (for the next cleanup)

- 047: `layout` `field`, `nearfield`. 080: `layout` `peec`, `crates/lohuwika-math/`. 200: shooting, `cli/src/step_cmd.rs`.
- 221, 358, 359: `transient.rs`, `compiled/`, `reduce.rs`, `vdmos.rs`, `pin_current.rs`, `settings.rs` of the engine; `directives.rs`,
  `elements.rs`, `measure.rs`, `mod.rs`, `temperature.rs` of the import.
- `layout/src/coil/` (362), all tests, `crates/lohuwika-mcp/` (025, 026 were merged on the same day).
- What was not read is in the report.
