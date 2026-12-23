# 270 - Summary

- Result: the file of `lohuwika run --format bin -o` holds no folder of the netlist, of the part libraries or of
  their dependencies, only file names. `--reuse` takes old and new files. Docs:
  [cache.md](../../../docs/api/cache.md#folders-in-the-files).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/270-binary-result-local-path/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the key has two forms with the same lines: with folders for the cache, without them for result files (first line `lohuwika result key 2`) | R2; the table format `LHWKTAB2` stays |
| 2026-12-23 | a library line in a file is file name, checksum and a hash (FNV-1a 64) of the path | `--reuse` with a library in another folder is refused as before |
| 2026-12-23 | E1460 names the whole path of the own run | text as before |
| 2026-12-23 | netlist lines stay as they are | they decide the values; `.include` and `.lib` lines are not in the key |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test cache` (C1, C2) | 31 passed; 0 failed |
| the same without the fix | `binary_file_holds_no_folder` fails, as wanted |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2593 passed 0 failed 17 ignored (batch of 273 277 265 269 270) |

## Test changes

None.

## Not verified, open points

- Somebody who guesses the whole path of a library can check the guess with the hash. The path cannot be read from it.
- Files written before keep their folders.
- "Old file" is tested with a cache entry of the same program: it has exactly the old form. A file of an older build
  is refused by `--reuse` as before (checksum of the program).
- Windows was not run here.
