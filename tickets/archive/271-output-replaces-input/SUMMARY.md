# 271 - Summary

- Result: an output that is the netlist, another input or another output of the same call is a usage error (exit code
  2) before anything is written, for all commands with output files. Docs:
  [transient.md](../../../docs/api/transient.md#files-that-are-never-replaced).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/271-output-replaces-input/PROGRESS.md` on the ticket branch, the commit before the
  archive commit. It holds the list of all output options.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | plain usage error without a new code | like the old check of `convert` |
| 2026-12-23 | same file: device and inode on Linux and macOS, `canonicalize` on Windows; not there yet: canonical folder and name | the system decides, no guess |
| 2026-12-23 | devices, pipes and `/dev/stdout` are not compared | several outputs may go to `/dev/null` |
| 2026-12-23 | included files and libraries are looked for only when an output replaces an existing file | time |
| 2026-12-23 | `--reuse a.bin -o a.bin` is refused too | it replaced the stored result |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test outputs` (C1 to C3) | 9 passed; 0 failed |
| the same without the check | 6 tests fail, as wanted |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2611 passed 0 failed 17 ignored (batch of 271 276 272 268 274) |

## Test changes

None.

## Not verified, open points

- Windows was not run here. Not found there: hard links, two new files whose names differ only in case.
- Not checked: images in the folder of `--png-dir`, symbol files of `import asc`, a data file of a library dependency outside of `--library`, files
  named in the `--cosim` file. No protection when another program changes a file in between.
- The time of the check was not measured.
