# 315 - Progress

Updated: 2026-12-23 11:16 UTC

## State

R1 to R4 are done with tests and docs. The branch `ticket/305-max-ram-peak-varies--batch` is merged into this branch.

## Next step

Review, full local run, merge.

## Decisions and assumptions

- 2026-12-23: two parts are the same when the part files and all data files are the same, line ends aside. A data file that is
  missing or cannot be read is not the same. Why: the result must not depend on the order of the libraries.
- 2026-12-23: the text of E0123 names the data files that differ, only when the part files are the same.
- 2026-12-23: `merge` refuses a file of a source library with and without `--force`, also the file of a dropped part. A new
  folder inside of a library stays allowed. Why: only an existing source file can be lost.
- 2026-12-23: the check for UTF-8 comes after the other checks of a data file. Why: a wrong cell keeps its message and place.
- 2026-12-23: `lohuwika fit` and `.stim` files of netlists are unchanged. Why: R4 is about the check of a library.

## Ideas

None.

## Rejected approaches

- Comparison of the parsed numbers of data files: the unit line and comments would need rules of their own.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` | 379 passed; 0 failed; 2 ignored |
| `cargo test --release -p lohuwika-cli`, 8 test files, fast tests | 179 passed; 0 failed |
| new tests with the old code | `lohuwika-libcheck` 3 passed; 9 failed. `lohuwika-cli` 1 passed; 3 failed |
| clippy, whole workspace; `cargo fmt --all --check` | clean |

## Test changes

None.

## Open problems

None.
