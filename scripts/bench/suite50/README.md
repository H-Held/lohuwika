# suite50

50 netlists (`netlists/`) and a tool (`tool/`) to compare two `lohuwika` binaries.

Classes, from the first comment line `* suite50: class=short|long category=...`:

- `short`: under 40 ms wall time. Start-up and output cost.
- `long`: 2.5 to 8 s wall time. Solver cost.

## Build

Own Cargo workspace, standard library only:

```sh
cargo build --release --locked --manifest-path scripts/bench/suite50/tool/Cargo.toml
S=scripts/bench/suite50/tool/target/release/suite50
```

Two engines to compare, for example the base `dev` and a branch, each built with
`cargo build --release --locked -p lohuwika-cli` into its own `CARGO_TARGET_DIR`.

## Commands

| Command | Compares | Exit 0 when |
|---|---|---|
| `$S same <base> <new> [--threads <n>] netlists/*.cir` | CSV of `lohuwika run -o` byte for byte; prints the first different line | all equal |
| `$S speed <base> <new> [--runs <n>] netlists/*.cir` | median wall time of `n` runs (default 5), factor base / new per netlist, geometric mean per class | class `long` at least 2.0 and no `long` netlist below 0.95 |
| `$S case <base> netlists/x.cir` | checks a new netlist: class time, nRMS against a reference run with 100 times tighter tolerances, LTspice if `LTSPICE_EXE` is set | class and nRMS hold |

Exit 1: a comparison failed, or a CSV file cannot be compared (missing, empty, only the
header, a row with more or fewer cells than the header, a value that is not finite; the
error names the file with the problem, and the line or time). Also so for `case`.
Exit 2: usage (also an option the command does not take, such as `--runs` for `same`; the
usage text follows the error) or a run failed. `case` checks the other netlists first.

`case` shows the memory as `unknown` when the engine gives `"peak_rss_bytes":null`
(`docs/api/timing.md`).

Data (outputs, reference runs) go to `$XDG_CACHE_HOME/lohuwika-perf` (Windows
`%LOCALAPPDATA%\lohuwika-perf`), never into the repository.

`speed` measures wall time of whole processes on the machine it runs on: close other work,
use the same machine for both binaries.

## Example (LoHuWiKa#161)

```sh
$S same  ~/t-dev/release/lohuwika ~/t-161/release/lohuwika scripts/bench/suite50/netlists/*.cir
$S same  ~/t-dev/release/lohuwika ~/t-161/release/lohuwika --threads 1 scripts/bench/suite50/netlists/*.cir
$S speed ~/t-dev/release/lohuwika ~/t-161/release/lohuwika scripts/bench/suite50/netlists/*_l*.cir
```
