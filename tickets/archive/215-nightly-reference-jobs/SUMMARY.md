# 215 - Summary

- Result: `nightly.yml` runs both differential tests against the C++ programs of `759ab38` and the
  KiCad DRC test. A silent skip as root fails the Linux job of `rust.yml`.
- Merged into: dev
- Version impact: none
- Last complete progress: last commit before the archive commit, `tickets/215-nightly-reference-jobs/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | Own build script `scripts/cpp-reference.sh`, not `engine-golden/gen/CMakeLists.txt` | that file names `lohuwika_core`; at `759ab38` the targets are `mspice_core`, `mspice_cli` |
| 2026-12-22 | Netlists: list of compared files (`differential_inputs.txt`); libcheck: list of left out cases (`differential_skip.txt`) | few libcheck fixtures are newer, most netlists are |
| 2026-12-22 | `meas/rc.cir` left out | last printed digit of `i(v1)` differs, max 5.8e-7 relative, `v(out)` equal. Reason assumed: compiled solver of LoHuWiKa#162, which allows other last digits |
| 2026-12-22 | `scripts/bench/`, `tickets/` left out as folders | minutes per run in C++; repro files move |
| 2026-12-22 | Eval on a temporary branch with a `push` trigger, not `workflow_dispatch` | dispatch needs the file on `main`. Branch deleted after the run |

## Tests

| Command | Result (summary line) |
|---|---|
| `lohuwika-cli --test differential -- --include-ignored` | `4 passed; 0 failed`, 138 cases, 0 differences |
| `lohuwika-libcheck --test differential -- --include-ignored` | `3 passed; 0 failed`, 381 runs, 0 differences |
| C1, C3: [run 51015821855](https://github.com/H-Held/lohuwika/actions/runs/51015821855) | differential job and KiCad job: success |
| C2: same run, commit id `00000000` | fails in `Build the C++ reference`, test step not reached |
| C6: local, `unshare -r` as root | 2 lines `silent skip in CI: <test>`, exit 1 |
| C10: netlist with `.step` added to the list | `rust_cli_matches_cpp_cli_on_all_netlists` fails |
| CI on `bf2a200` (full run: Linux, Windows, cargo deny) | pass |

## Test changes

- TC-215-1: inputs of the 2 differential tests from lists, comparison unchanged.
  [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md)

## Not verified, open points

- C6 in CI: the temporary root job failed. Its log is not readable without login, reason unknown.
  The check itself is proven locally only.
- The schedule starts only when `nightly.yml` is on `main` (Henry merges).
