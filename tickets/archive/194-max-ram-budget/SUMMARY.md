# 194 - Summary

- Result: done. `lohuwika run --max-ram <size|auto>` and `max_ram` in `[simulation]` of the
  project file set the RAM budget of the results; above it blocks go packed to the temporary
  file (165). `auto`: 60 % of (free room + results already in RAM); free room = smallest of
  `MemAvailable`, cgroup v2 limits, Windows job object limits. One budget per process: all
  tables share one counter (R6, ready for 199). Bad value: exit 2,
  `lohuwika: error E1070: --max-ram needs a size like 512M or 8G, or auto`. `--timing`: new
  keys `ram_budget`, `ram_budget_bytes`, `ram_free_bytes`, `spilled_bytes`. API:
  `Settings::max_ram`, `table::{ram_budget, free_ram_room, results_in_ram}`,
  `Table::{ram_bytes, spilled_bytes}`. Docs: `docs/api/transient.md` (section and E1070
  explain), `timing.md`, `table-file.md`, `cache.md`.
- Merged into: `dev`
- Version impact: Y
- Last complete progress: `a0d3482` (`PROGRESS.md`).
- Base commit: `3b9ed2b`.

## Decisions

- 2026-12-21: limit in `Settings::max_ram`, usage counter process-wide. Why: a static limit
  leaks between parallel in-process CLI calls and unit tests; the CLI gives every run the same
  value, so one budget per process holds (R6). 199 reads `ram_budget` and `results_in_ram`.
- 2026-12-21: auto budget adds the results in RAM to the free room. Else it shrinks while
  they fill the RAM. Given budget: checked per block (atomic counter); `auto`: every 64
  blocks (system call), as 165.
- 2026-12-21, R3 60 %: measured (below). 90 % ran with peak 98 % of a 1 GiB cgroup, 100 % was
  killed; overhead above the budget about 85 MiB on `rc_l3` (solver, writer, packing). 60 %
  leaves 40 % for that, larger circuits, page cache of the temporary file and other programs.
- 2026-12-21: sizes binary (`M` = 1024^2), either case, decimal point (`1.5G`); `auto` only
  lower case, as `--threads auto`. Project file: string as for the option, or whole bytes.
- 2026-12-21: invalid project `max_ram`: exit 2 without code, as `threads` (008):
  `lohuwika: error: <file>:<line>: max_ram needs a size like 512M or 8G, or auto`.
  `--max-ram` wins, also `--max-ram auto`.
- 2026-12-21: `.step`/`--mc`/`--wc` take project `max_ram` too; unreadable project file
  ignored there (steps ignored the file before).
- 2026-12-21: Windows job: process limit minus own commit (`PrivateUsage`), job limit minus
  job commit (`JobObjectMemoryUsageInformation`, older systems own commit). Innermost job.
- 2026-12-21: packed blocks kept in RAM (temporary file full) outside the budget, 165 rule
  unchanged. Cache hits (`--cache`, `--reuse`) fill their table with `auto`.
- 2026-12-21, deviation: R5 on `rc_l3_longladder` (most result bytes per second of suite50;
  `filt_l3` 10 % larger but 4 times slower), stop 56 ms (T) and 112 ms (2T): at the suite50
  stop no netlist reaches 1 GB of results (largest 163 MiB).

## eval.md checks (Linux, i7 8 cores, 15 GB, shared with 2 other builds)

| # | Result |
|---|---|
| C1 | pass: `rc_l1_grid` stop 55 ms (463 625 rows, 1.2 GB): `--max-ram 1G` spilled 70.8 MB packed; SHA-256 of the CSV equal to default (`6410248f…`); default `spilled_bytes` 0. Test `a_small_budget_spills_and_gives_the_same_csv` |
| C2 | pass: test `invalid_sizes_give_e1070` (`0`, `-1`, `8X`, `1.5.0G`, `auto8`, empty, no value; also with `.step`) |
| C3 | not run: Windows only. Test `crates/lohuwika-core/tests/job_limit.rs` (job with 2 GiB limit, budget <= 60 %) runs in Windows CI; compiled and clippy clean for `x86_64-pc-windows-gnu` here |
| C4 | pass: `--max-ram 1G`, `rc_l3` T/2T, peak RSS median of 5, interleaved: CSV 1 159 700 480 / 1 162 813 440 B (1.003), bin 1 099 505 664 / 1 099 411 456 B (1.000) |
| C5 | pass: suite50 `same` base `3b9ed2b` vs branch: default 50 of 50, `--max-ram 1G` 50 of 50, `--max-ram 64M` 50 of 50 (spills) |

Share sweep (1 GiB cgroup, `MemorySwapMax=0`, `rc_l3` stop 56 ms, 1.2 GB results, 3 runs each,
peak RSS same in every run): 50 % 596 MiB, 60 % 697, 70 % 799, 80 % 902, 90 % 1002, 100 %
killed; `auto` budget 605 MiB, peak 658 MiB; base (free minus 1 GiB) spills at once, 155 MiB.

Speed (no claim, check only): suite50 `speed --runs 5`, 6 long netlists, base vs branch:
geometric mean 1.00 (0.94 to 1.03); `rc_l3` (0.94) again with `--runs 7` twice: 1.01, 1.03.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` (dev `3ea7b04` merged) | 1784 passed, 4 failed, 14 ignored |
| `cargo test --release --locked -p lohuwika-cli --test max_ram` | 8 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-core --lib -- sim::circuit` | 50 passed; 0 failed |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass (Rust 1.100) |
| `cargo clippy -p lohuwika-core -p lohuwika-cli --all-targets --locked --target x86_64-pc-windows-gnu -- -D warnings` | pass |
| suite50 `same`, merged binary default vs `--max-ram 64M` | `same: 50 of 50 equal` |

The 4 failures: `crates/lohuwika-layout/tests/field.rs` (c1, c4, c5, c6), `no headless browser:
install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER`. No browser on this machine;
crate not touched; merge without them as LoHuWiKa#135 (Dennis, 2026-12-21). CI has Chrome.

## Test changes

None. New: `crates/lohuwika-cli/tests/max_ram.rs` (8), `ram.rs` unit tests (2), `table.rs`
(3), `spill.rs` (2), `crates/lohuwika-core/tests/job_limit.rs` (1, Windows only).

## Not verified

- Windows: job object limit (`QueryInformationJobObject`, `K32GetProcessMemoryInfo`), C3
  test: compiled and clippy clean for `x86_64-pc-windows-gnu`, not run. CI runs it.
- macOS: free RAM unknown as before (`auto` never spills); `--max-ram` works (not run).
- Merge commits `4137296` and `d3d8111` (dev into branch) lack the `Co-Authored-By` trailer (pushed, no
  force-push).

## Open points

- 199 builds on `table::ram_budget` and `table::results_in_ram`: before a run starts, check
  `results_in_ram() + expected <= ram_budget(max_ram)`.
- Cleanup due: 188, 187, 191, 196, 194 merged since cleanup 208 (not created here, by order).
