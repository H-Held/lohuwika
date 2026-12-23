# 306 - Progress

Updated: 2026-12-23 10:15 UTC

## State

R1 to R4 are done, C1 to C4 pass. `ticket/304-cleanup` is merged into the branch.

## Next step

Review, full test run and merge by the coordinator.

## Decisions and assumptions

- 2026-12-23: new code E0709 for the baseline of another board, exit 1. Reason: E0707 and E0708 have other texts; one message fits both options.
- 2026-12-23: `..`, `/`, `\`, `:`, `*`, `?`, `"`, `<`, `>`, a vertical bar and control characters are refused on every system, for every tool. Reason: the config is shared between systems, and Windows refuses them or writes elsewhere (`:`).
- 2026-12-23: group names that differ only in case are E0705. Reason: on Windows and macOS both use one file. A Linux config with such names must be changed.
- 2026-12-23: names that Windows reserves (`CON`) are allowed. Reason: the file name starts with `baseline-<tool>-`, so it is not reserved.
- 2026-12-23: the owner is checked before the tool runs. Reason: `dc` and `field` write other files.
- 2026-12-23: a link to the board, or its name in other case on Windows, is the same board. Reason: the paths are compared after resolving them.
- 2026-12-23: a baseline without `board`, or one that is not JSON, can be saved over as before. Reason: R4; for `--compare` a broken file stays E0707.

## Ideas

None.

## Rejected approaches

- A file name with the name of the board: the file name is documented, old baselines would be lost.
- A check of the final path only: a group `a/b` would still make a folder.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test config_baseline`, old code | 19 passed; 4 failed: the new tests for C1, C3 and C4, names, and "before the tool". `victim.json` was replaced |
| `cargo test --release -p lohuwika-layout` without medium and slow | 291 passed; 4 failed. 4 tests of `field.rs` need a browser and fail here, as before. |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs --test docs_commands --test inductor_docs --test coupled_inductor` | 37 passed; 0 failed |
| clippy, whole workspace | clean |

## Test changes

None.

## Open problems

- Not run on Windows or macOS.
- `.lohuwika-layout` itself may be a link that leads elsewhere. This is not checked.
- `baseline_path` is public and still takes any group name. Only `run` checks it, through the config.
