# Testing

Rules and time classes: [WORKFLOW.md](WORKFLOW.md#tests). Run commands from the
repository root.

## Commands

| Scope | Command |
|---|---|
| Format | `cargo fmt --all --check` |
| Lint | `cargo clippy --workspace --all-targets --locked -- -D warnings` |
| Licences | `cargo deny check` |
| All tests | `cargo test --workspace --release --locked --no-fail-fast` |
| Fast tests | `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow` |
| Library data | `cargo run --release --locked -p lohuwika-libcheck -- check --deny-warnings library/` |

24 tests are `#[ignore]`. The tests that compare with C++ binaries are described
in [RUST_MIGRATION.md](RUST_MIGRATION.md#using-the-c-reference-after-r4). The
KiCad DRC tests need `kicad-cli`. The co-simulation test against a real
endpoint needs env `LOHUWIKA_EMU` (path of a `lohuwika-emu` binary); the ESP32-S3
test (C16 of LoHuWiKa#057, `speed_slow`, Linux) also needs `LOHUWIKA_EMU_ROOT`, a
lohuwika-emu checkout with `downloads/` (QEMU and the built examples):
`cargo test --release -p lohuwika-cli --test cosim -- --ignored`. The 3 tests of
`examples/esp32-demo` with its firmware (LoHuWiKa#058) need the same:
`cargo test --release -p lohuwika-cli --test esp32_demo -- --ignored`. The cost of
`--progress=json` (LoHuWiKa#019) needs a quiet machine:
`cargo test --release -p lohuwika-cli --test progress -- --ignored`. The MCP check against a running KiCad 10 with the IPC API on
(LoHuWiKa#021): `cargo test -p lohuwika-mcp --test real_kicad -- --ignored --nocapture`.

## Test programs

Cargo builds and runs one program per test target. In `lohuwika-cli` most files of `tests/` are modules of one of 8
programs, `tests/suites/suite_*.rs` (`autotests = false`). Test names start with the file name: `op::c1_divider` is
`c1_divider` of `tests/op.rs`. To find the program of a file: search `tests/suites/` for it.

```sh
cargo test --release -p lohuwika-cli --test suite_analyses op::               # all tests of tests/op.rs
cargo test --release -p lohuwika-cli --test suite_analyses op::c1_divider     # tests with this in their name
cargo test --release -p lohuwika-cli --test timing                            # a file that is its own program
```

**New test file** in `crates/lohuwika-cli/tests/`:

- Normal case: two lines in the suite of its topic, `#[path = "../name.rs"]` and `mod name;` (module name = file
  name). In the file, `use crate::support;` instead of `mod support;`, the same for `part_file`, `balance`,
  `small_signal` and `fake`. A helper that the suite does not declare yet needs its own `#[path]` and `mod` lines there.

| Suite | Topic |
|---|---|
| `suite_command_line` | command line, options, output files |
| `suite_checks` | measurements, checks, reports, repository rules |
| `suite_analyses` | `.op`, `.dc`, `.ac` family |
| `suite_time_domain` | transient and steady state methods |
| `suite_circuits` | circuits, devices, regressions |
| `suite_parts` | library parts, stimulus |
| `suite_machines` | motors, sources, controls |
| `suite_interfaces` | import, communication, protocol |

- Own `[[test]]` entry in `Cargo.toml` with the reason as a comment, and `mod support;` in the file, when the file
  changes state of the process (environment, current folder, stop flag, `--max-ram` budget, own allocator), measures
  time or memory, or is named with `--test` in docs, scripts, `.github/` or a ticket.
- Tests of one program run in parallel threads of one process: scratch paths come from `support::unique_temp_dir`.

`tests/test_targets.rs` fails on a file in no program or in two.

## Test levels

Behaviour decides the level of a test, not its folder. The first row that fits wins.

| Level | A test that |
|---|---|
| `e2e` | starts a program or needs an external one (KiCad, lohuwika-emu, a shell), also from `src/` |
| `unclear` | may do so or may run the command line; the source does not show it |
| `int-cli` | runs a whole command line in the process: `lohuwika_cli::run` or its equivalents |
| `unit` | is in `src/`, or in `tests/` and calls no product code (own helpers, repository files) |
| `int-lib` | every other test in `tests/`: a library API |
| `doc` | doc test |

Count, without a build:

```sh
python3 scripts/test-levels.py                        # table per crate and level
python3 scripts/test-levels.py --csv levels.csv       # one line per test, with the reason
python3 scripts/test-levels.py --check cargo-test.log # names against a log, exit 1 on a difference
python3 scripts/test-levels-selftest.py               # test of the script
```

The script reads the source, so it follows calls, not run time values. A method on a value of
unknown type counts for every type of that name in reach. Tests count for both Windows and Linux.

## Test pairs

[TEST_PAIRS.md](TEST_PAIRS.md) names the positive and the negative test of every public feature,
command, option and diagnostic code (LoHuWiKa#003). `crates/lohuwika-cli/tests/test_pairs.rs` checks
it in every test run:

- `TEST_PAIRS: <feature>: missing <positive|negative> test`: no test in the row, or no row.
- `TEST_PAIRS: <feature>: unknown test <name>`: no such test, or it is ignored.

## Oracle data

Reference formulas, target values and tolerances of physics, target and
cross-check tests (LoHuWiKa#211, #212, #214).

- Oracle data only in `crates/<crate>/tests/oracle/` or `engine-golden/`. Test
  code reads it from there.
- No limit literal in test code: every tolerance and target value comes from
  the oracle files.
- Both folders are [protected files](WORKFLOW.md#protected-files). A change
  needs Henry's decision, also for "this looks like a bug". Owner in
  `.github/CODEOWNERS`.
- Existing test data stays where it is. Only new oracle data uses the folders.

## Physics invariants

Reference is maths and physics, not another simulator and not own output
(LoHuWiKa#211). They check the solver, not the part models. Tests:
`crates/lohuwika-core/tests/invariants.rs`, `mms.rs`. Circuits, limits, derivations and
covered devices: [tests/oracle](../crates/lohuwika-core/tests/oracle/README.md).

| Req | Invariant | Line starts with | Limit |
|---|---|---|---|
| R1 | Tellegen: Σ v·i over all branches is 0, every time point | `TELLEGEN:` | 1e-9 · Σ \|v·i\| + 1e-15 W |
| R2 | Kirchhoff current law: every node, every time point | `KCL:` | 1e-9 · Σ \|i\| + 1e-15 A + 4 · eps · largest G · \|v\| of the circuit (rounding, LoHuWiKa#245) |
| R3 | Lossless LC: trapezoid keeps the energy over 100 periods, backward Euler loses energy in every step | `ENERGY:` | 1e-6 relative; strictly decreasing |
| R4 | Superposition of two sources | `SUPERPOSITION:` | 1e-9 relative |
| R5 | Impedance scaling: R, L · k, C / k: same voltages, currents / k | `SCALING:` | 1e-9 relative |
| R6 | Convergence order: trapezoid 2, backward Euler 1 | `ORDER:` | ± 0.3 |
| R7 | Manufactured solution on an RC node | `MMS:` | error bound of the method for step h |

- **Tolerance rule:** limits come from the maths of the method, never from the
  current output. Tighter is allowed, looser only with Henry's decision. Solver
  tolerances are set per circuit, tight enough for the limit.
- **R6 method:** fixed steps h, h/2, h/4, h/8 against the closed solution. e = largest
  error over all time points. Observed order = log2(e(h) / e(h/2)), each pair must fit.
- **Failure:** one line `<INVARIANT>: <circuit>: t=<s>, node|branch=<name>, value=<x>,
  limit=<y>`. A broken invariant is a bug ticket, not a looser limit.
- Every checker has a `*_detects_*` test with corrupted data.

## Exact solutions

[`crates/lohuwika-cli/tests/analytic.rs`](../crates/lohuwika-cli/tests/analytic.rs) compares
`lohuwika run` with closed inverse Laplace transforms (LoHuWiKa#082): RC and RL step, RC ramp, RC
sine from t = 0, series RLC (under-, over- and critically damped), parallel RLC with a current step,
two RC stages. Run: `cargo test --release -p lohuwika-cli --test analytic`.

**Tolerance** at time t, h = largest step of `.tran`:

`reltol · |x| + abstol + h² / 2 · M2 + t · h² / 12 · M3`

- `M2`, `M3`: bounds of the second and third derivative of the exact solution.
- `h² / 2 · M2`: the one backward Euler step after the start. `h³ / 12 · M3`: local error of one
  trapezoid step, at most `t / h` steps of size h. Shorter steps give less.
- Why the errors only add up: in a passive linear circuit with the state scaled to energy
  (`√C · v`, `√L · i`) the free response never grows, and neither method makes an error grow. So the
  derivatives are taken in this norm too.
- `reltol · |x| + abstol`: limit of the step control.
- Never a chosen number: a new case brings its formula, its derivation and its derivatives.

[`crates/lohuwika-layout/tests/dc_exact.rs`](../crates/lohuwika-layout/tests/dc_exact.rs) compares
the tool `dc` with exact resistances of flat conductors: squares and rectangles, right-angle bend,
ring, width step (conformal maps, derivations in the file). Run:
`cargo test --release -p lohuwika-layout --test dc_exact`.

## Nightly jobs

`.github/workflows/nightly.yml` (LoHuWiKa#215), every night on `dev`, or by hand:

| Job | Runs | Needs |
|---|---|---|
| Differential tests | `--test differential -- --ignored` of `lohuwika-cli` and `lohuwika-libcheck` against the C++ programs of commit `759ab38` | `scripts/cpp-reference.sh`: `cmake`, `ninja`, `g++`, `cargo`; cached per commit |
| KiCad DRC | `--test kicad_drc -- --ignored` of `lohuwika-route`, without path filter | KiCad 10 |

Schedules start only when the file is on `main`. Locally:

```sh
scripts/cpp-reference.sh target/cpp-reference
export LOHUWIKA_CPP=$PWD/target/cpp-reference/bin/lohuwika
export LOHUWIKA_LIBCHECK_CPP=$PWD/target/cpp-reference/bin/lohuwika-libcheck
cargo test -p lohuwika-cli --release --test differential -- --ignored
cargo test -p lohuwika-libcheck --release --test differential -- --ignored
```

- **Inputs:** `crates/lohuwika-cli/tests/differential_inputs.txt` and
  `crates/lohuwika-libcheck/tests/differential_skip.txt`. The C++ programs do not know newer
  features. Every left out input has a reason there. New netlist without a newer feature: add a
  `run` line.
- **Skip rule:** in CI a skipped test is a failure. The Linux job of `rust.yml` runs `mech_cli`
  and `trace_log` with `--show-output`; `scripts/ci-silent-skip.sh` fails with
  `silent skip in CI: <test>` on a line `skipped: folder writable (root?)`. Local runs as root
  still skip.

## Windows GNU: linker

Only for the target `x86_64-pc-windows-gnu`. Rust uses the first
`x86_64-w64-mingw32-gcc` in `PATH`. The one from Strawberry Perl (GCC 13.2)
links its own `exp`, `log` and `pow`. Then 2 golden cases fail. Use MSYS2 UCRT64
instead. PowerShell, default MSYS2 folder:

```powershell
$env:PATH = "C:\msys64\ucrt64\bin;$env:PATH"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "C:\msys64\ucrt64\bin\x86_64-w64-mingw32-gcc.exe"
```

Both lines were set in the passing test run. Afterwards, do not reuse binaries
that were linked with another linker: run `cargo clean` or use a new
`CARGO_TARGET_DIR`.

## State on 2026-12-01

- Windows GNU, MSYS2 linker: 617 passed, 0 failed, 4 ignored. This was before
  the 3 helper tests of TC-001-1. Current numbers: `SUMMARY.md` of the ticket.
- Linux: 4 golden cases fail, see [engine-golden](../engine-golden/README.md#platform).

Since LoHuWiKa#009 (2026-12-08) the golden data use the same maths on every system
(`lohuwika-math`): all 73 golden cases pass on Linux, see
[engine-golden](../engine-golden/README.md#platform).

## Set a time class

- Put the test into a module `speed_medium` or `speed_slow`.
- Measure first: release build, median of 3 runs. Note the times in
  `PROGRESS.md`. A wrong class is test manipulation.
