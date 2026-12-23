# 306 - Summary

- Result: a `[[group]]` name that a file name cannot hold is E0705 with file and line, and `--save-baseline` and `--compare` with the
  baseline of another board are the new error E0709. No file changes in both cases. Docs:
  [layout.md](../../../docs/api/layout.md#baseline---save-baseline---compare).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/306-layout-baseline-overwrites/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | new code E0709 for the baseline of another board, exit 1 | E0707 and E0708 have other texts; one message fits both options |
| 2026-12-23 | `..`, `/`, `\`, `:`, `*`, `?`, `"`, `<`, `>`, a vertical bar and control characters are refused on every system, for every tool | the config is shared between systems, and Windows refuses them or writes elsewhere (`:`) |
| 2026-12-23 | group names that differ only in case are E0705 | on Windows and macOS both use one file. A Linux config with such names must be changed |
| 2026-12-23 | names that Windows reserves (`CON`) are allowed | the file name starts with `baseline-<tool>-`, so it is not reserved |
| 2026-12-23 | the owner is checked before the tool runs | `dc` and `field` write other files |
| 2026-12-23 | a link to the board, or its name in other case on Windows, is the same board | the paths are compared after resolving them |
| 2026-12-23 | a baseline without `board`, or one that is not JSON, can be saved over as before | R4; for `--compare` a broken file stays E0707 |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test config_baseline`, old code | 19 passed; 4 failed: the new tests for C1, C3 and C4, names, and "before the tool". `victim.json` was replaced |
| `cargo test --release -p lohuwika-layout` without medium and slow | 291 passed; 4 failed. 4 tests of `field.rs` need a browser and fail here, as before. |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs --test docs_commands --test inductor_docs --test coupled_inductor` | 37 passed; 0 failed |
| clippy, whole workspace | clean |
| full local run | 3368 passed 0 failed 17 ignored (batch of 300 303 305 306 307) |

## Test changes

None.

## Not verified, open points

- Not run on Windows or macOS.
- `.lohuwika-layout` itself may be a link that leads elsewhere. This is not checked.
- `baseline_path` is public and still takes any group name. Only `run` checks it, through the config.
