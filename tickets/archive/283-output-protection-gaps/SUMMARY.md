# 283 - Summary

- Result: `run -o <dir>/` no longer replaces an included file or a CSV of a part library, `--fft-out` counts `.fft` lines of
  included files, a config with the old default name is protected in `layout`, `mech` and `route`, and `report --pdf` no longer
  replaces the waveforms or a netlist of a result. All give exit code 2 before anything is written.
  Docs: [transient.md](../../../docs/api/transient.md#files-that-are-never-replaced).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/283-output-protection-gaps/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `-o <dir>/` protects every file `<number>.csv` or `.bin` that is there, whatever the number of runs | the number of runs of `.step` is known only after the netlist is read; the old rule did the same for the netlist |
| 2026-12-23 | links count: `<dir>/1.csv` that leads to an included file is refused | the run would write through the link |
| 2026-12-23 | two old runs that are hard links to one file are no clash | files of an earlier run are written again as before |
| 2026-12-23 | R4: `test -o` and `robust --json` have no gap; `report --pdf` had one, closed here | `--pdf y.csv` replaced the waveforms of the result `y.json`; the same for the netlist of a result and its included files |
| 2026-12-23 | `report --pdf` looks for results only when the file is there and does not end with `.pdf` | results are read twice only in the doubtful case; `[report] sources` are always checked |
| 2026-12-23 | with a config of the new name next to it, the old one may be replaced | it is not read then |
| 2026-12-23 | `lib.rs` is not changed | ticket 012 works there |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli -- --skip speed_medium --skip speed_slow` | 1155 passed; 0 failed |
| `--test outputs --test test_pairs` (C1 to C4, R4) | 15 passed and 3 passed; 0 failed |
| `--test outputs` with `src/` as before the fix | 5 new tests fail, the other 10 pass: `a_run_of_a_folder_that_is_an_input_is_refused`, `a_run_of_a_folder_that_is_library_data_is_refused`, `spectra_of_included_files_are_counted`, `a_config_with_the_old_name_is_refused`, `test_robust_and_report_refuse_what_they_read` |
| clippy, whole workspace, and `cargo fmt --all --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2763 passed 0 failed 17 ignored (batch of 283 284 285) |

## Eval

- C1: passed, `--mc`, `--wc`, `.step`, included file and library CSV.
- C2: passed.
- C3: passed for `layout dc --loss-out`, `mech modal --json`, `route --json`.
- C4: passed.

## Test changes

None.

## Not verified, open points

- Not run on Windows. Two new files whose names differ only in case stay unprotected there, as documented since 271.
- The images in the folder of `--png-dir` stay unprotected, as documented.
- `run -o <dir>/` refuses an included `<dir>/57.csv` also with `--mc 2`.
