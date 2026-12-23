# 270 - Progress

Updated: 2026-12-23 03:25 UTC

## State

Done. The file of `run --format bin -o` has its own form of the key without folders. Not committed.

## Next step

Full test run and merge by the coordinator.

## Decisions and assumptions

- 2026-12-23: the key has two forms with the same lines: `text` for the cache (as before) and `file` for result
  files, first line `lohuwika result key 2`. The table format stays `LHWKTAB2`.
- 2026-12-23: a library line in a file is `<file name> <checksum> <FNV-1a 64 of the path>`. Without the hash
  `--reuse` would take a file for a library in another folder, which it did not before. Somebody who guesses the
  whole path can check the guess with the hash. Documented.
- 2026-12-23: `--reuse` compares the old form first, the new one only if the file has its first line. E1460
  still names the whole path, taken from the own run, not from the file.
- 2026-12-23: lines of the netlist stay in the key as they are. `.include` and `.lib` lines are not in it.

## Rejected approaches

- `without_folder` of the HTML report: it keeps folders inside of a library and does not know the folder of a
  dependency; R1 asks for file names only.
- No hash: accepts more than before.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test cache` (C1, C2) | 31 passed; 0 failed |
| the same with the old text in `extra_for_file` | `binary_file_holds_no_folder` fails, 30 passed; 1 failed |
| `--lib`, `compact_results`, `stream_output`, `record_checks`, `docs_commands`, `test_pairs`, `timing`, `cli_binary` | 88 + 48 passed; 0 failed |
| clippy, whole workspace | clean |

## Test changes

None.

## Open problems

- Windows not run here.
