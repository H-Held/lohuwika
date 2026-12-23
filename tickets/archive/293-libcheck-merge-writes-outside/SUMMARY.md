# 293 - Summary

- Result: `lohuwika-libcheck merge` writes only inside of `-o` and replaces a file only with `--force`. The message names the
  first file in the way, and nothing is written. A part from outside of its library goes to
  `<library>/external/<part id>/`. Docs: [MERGING.md](../../../library/docs/MERGING.md#merging-into-one-directory).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/293-libcheck-merge-writes-outside/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | an outside part is merged to `external/<part id>/`, not refused | the library loads today |
| 2026-12-23 | the same place for names that differ only in case | on Windows, one of the two files would be lost |
| 2026-12-23 | a link below `-o` stops the merge, also with `--force` | it can lead outside |
| 2026-12-23 | `--force` removes the old file and writes a new one | a hard link would change a file elsewhere |
| 2026-12-23 | all places are checked before the first write | "nothing is written" |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libcheck` without slow classes | 196 passed; 0 failed; 2 ignored |
| 7 new tests in `cli.rs` with the old `merge.rs` | all 7 fail |
| `cargo test --release -p lohuwika-cli --test test_pairs --test docs_commands` | 10 passed; 0 failed |
| clippy, whole workspace | clean |
| full local run | 3143 passed 0 failed 17 ignored (batch of 238 293 294 295 297) |

## Test changes

None.

## Not verified, open points

- Not run on Windows. The case rule is tested on Linux only, with two files that differ only in case.
- A write that fails in the middle (full disk) can leave an incomplete result; with `--force` the old files are gone then.
- Old, not changed: `merge` copies data files as text, so bytes that are not UTF-8 become U+FFFD.
