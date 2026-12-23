# 315 - Bug: libraries with the same part but other data files count as identical; `merge` replaces source files

- Status: in-progress
- Difficulty: hard
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/315-libraries-same-part-other-data
- Merge into: dev
- Needs: none
- Related: 010, 293, 294, 313
- Decision: none
- Version impact: Z

## Goal

Three faults of library sets. (B1) Two libraries have the same part text but other CSV data: the part counts as identical and the
data of the first library is used. `lohuwika run` gives -1 A or -5 A, depending on the order of `--library`, no message, exit 0;
`lohuwika-libcheck merge` drops the second with W0124. (B6) `merge -o <folder of a source library> --force` replaces the
`library.toml` of the source. (B8) `merge` changes the bytes of a data file that is not UTF-8, and `check` accepts such a file.

## Requirements

- R1: Parts with the same id are identical only if the part file and all its data files are the same; else E0123 and `--on-conflict` count, in `run`, `test`, `library-test`, `check` and `merge`.
- R2: `merge` never writes over a file of a source library, also not with `--force`: an error that names the file, exit code as for other refused outputs, nothing changed.
- R3: `merge` copies data files byte for byte.
- R4: `check` reports a data file that is not UTF-8 (E0091 or the fitting existing code).

## Edge cases and errors

- Line ends that differ only in CRLF and LF: as for the part text today.
- `-o` around a source folder, links, relative paths, upper and lower case on Windows.
- A data file that is missing in one library.
- Speed: compare data files only when the part texts are the same.

## Affected areas

- `crates/lohuwika-libformat/src/library/mod.rs`, `util.rs`, `crates/lohuwika-libcheck/src/merge.rs`, `library/docs/MERGING.md`, `library/SPEC.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B1, B6, B8 of the cleanup 313. Exact inputs and outputs: `docs/reviews/2026-12-23-313-cleanup.md`.
