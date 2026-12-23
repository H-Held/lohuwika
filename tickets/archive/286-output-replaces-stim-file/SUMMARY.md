# 286 - Summary

- Result: no output of `run` replaces the measurement file of a `.stim` line (also in included files, also with `{...}` in the
  name) or a file in `profiles/` of a part library. Exit code 2, nothing written.
- Merged into: dev
- Version impact: Z

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the check reads the `.stim` lines itself, before the simulation is built | the outputs are checked before anything is opened |
| 2026-12-23 | with `{...}` in the name every file that fits is protected | the value is not known yet; `--mc` and `.step` can use several |

## Tests

- `cargo test --release -p lohuwika-cli --test outputs --test stimulus`: 17 and 42 passed, 0 failed
- without the fix `-o m.csv` ended with exit code 0 and lost the measurement (run by hand with the state before)
- Full local run: 2860 passed 0 failed 17 ignored (batch of 286 030 234 015 235)

## Test changes

None.

## Open points

- `{...}` in the name of a folder is not resolved.
- CSV files of a library that is only a dependency are checked only when the output lies in a given library folder (as in 271).
