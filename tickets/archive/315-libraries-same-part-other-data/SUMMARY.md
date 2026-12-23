# 315 - Summary

- Result: two libraries with the same part but other data files are E0123 in `run`, `test`, `library-test`, `check` and `merge`.
  `lohuwika-libcheck merge` never replaces a file of a source library and copies data files byte for byte. A data file that is
  not UTF-8 is E0091. Docs: [MERGING.md](../../../library/docs/MERGING.md#rules-in-short).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/315-libraries-same-part-other-data/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the same part: part file and all data files are the same, line ends aside; a missing data file is not the same | the order of `--library` must not change the result |
| 2026-12-23 | E0123 names the data files that differ | the part files are the same, so the user would search in the wrong file |
| 2026-12-23 | `merge` refuses source files with and without `--force`, also files of dropped parts | `--force` is for old results, not for sources |
| 2026-12-23 | a new output folder inside of a library stays allowed | no source file is lost |
| 2026-12-23 | the check for UTF-8 comes last | a wrong cell keeps its message and place |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` (C1 to C5) | 379 passed; 0 failed; 2 ignored |
| `cargo test --release -p lohuwika-cli --test library_data` (C1, C2 with `run`, `test`, `library-test`) | 4 passed; 0 failed |
| 7 other test files of `lohuwika-cli`, fast tests | 175 passed; 0 failed |
| new tests with the old code | 12 of 16 fail, as wanted; the other 4 are for behaviour that stays |
| clippy, whole workspace; `cargo fmt --all --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 3444 passed 0 failed 17 ignored (batch of 067 313 314 315) |

## Test changes

None.

## Not verified, open points

- Not run on Windows or macOS. The test with a link to a source file runs on Unix only.
- The 2 ignored tests compare with the C++ program, which is not here.
- `lohuwika fit` and `.stim` files still accept a measurement file that is not UTF-8.
