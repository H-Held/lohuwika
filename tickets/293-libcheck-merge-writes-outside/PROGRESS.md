# 293 - Progress

Updated: 2026-12-23 07:13 UTC

## State

Code, tests and docs are done. The full run and the merge are open.

## Next step

Review, full run, `SUMMARY.md`, merge.

## Decisions and assumptions

- 2026-12-23: a part from outside of its library directory is merged, not refused. Its place is
  `<library>/external/<part id>/<file>`, with its data files below. Reason: such a library loads today and must still merge.
- 2026-12-23: the same place for a part whose name, or the name of a data file, differs from another only in case. On
  Windows, one of the two would be lost.
- 2026-12-23: the folder is `external-2` when the library has an own `external`.
- 2026-12-23: a link below `-o` stops the merge, also with `--force` and also when it stays inside. `-o` itself can be a link.
- 2026-12-23: with `--force` a file is removed and written new. A hard link to a file elsewhere does not change that file.
- 2026-12-23: every place is checked before the first write. A write that fails later (full disk) can leave a part of the
  result; with `--force` the old files are gone then.
- 2026-12-23: the help text of `--force` says "replace files in the output directory". A folder with other files never
  needed `--force`.

## Rejected approaches

- Refusing a part with `..`: breaks the merge of libraries that work today.
- Only checking for `..` in the target: `p2/../common/x.toml` normalises to `common/x.toml`, without `..`. A test found it.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libcheck` without slow classes | 196 passed; 0 failed; 2 ignored (C++ program) |
| `cargo test --release -p lohuwika-cli --test test_pairs --test docs_commands` | 10 passed; 0 failed |
| clippy, whole workspace; `cargo fmt --check` | clean |

Before the fix, 7 of the 7 new tests in `cli.rs` failed. `merge_replaces_no_file_next_to_the_library_directories`: "assertion
`left == right` failed", left the text of the part, right "my own file".
`merge_replaces_a_part_file_only_with_force`: "status Some(0) ... merge: wrote 2 parts to out", expected exit code 3.
`merge_gives_outside_parts_separate_places`: the file below `external-2/` is missing.

## Test changes

None.

## Open problems

- `merge` reads files as text: bytes of a data file that are not UTF-8 become U+FFFD, although SPEC section 3 says "byte
  for byte". Old, not part of this ticket.
- Windows was not run here.
