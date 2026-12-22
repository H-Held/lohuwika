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

16 tests are `#[ignore]`. The tests that compare with C++ binaries are described
in [RUST_MIGRATION.md](RUST_MIGRATION.md#using-the-c-reference-after-r4). The
KiCad DRC tests need `kicad-cli`. The co-simulation test against a real
endpoint needs env `LOHUWIKA_EMU` (path of a `lohuwika-emu` binary); the ESP32-S3
test (C16 of LoHuWiKa#057, `speed_slow`, Linux) also needs `LOHUWIKA_EMU_ROOT`, a
lohuwika-emu checkout with `downloads/` (QEMU and the built examples):
`cargo test --release -p lohuwika-cli --test cosim -- --ignored`. The 3 tests of
`examples/esp32-demo` with its firmware (LoHuWiKa#058) need the same:
`cargo test --release -p lohuwika-cli --test esp32_demo -- --ignored`. 2 KCL tests of
[Physics invariants](#physics-invariants) wait for LoHuWiKa#245.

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
| R2 | Kirchhoff current law: every node, every time point | `KCL:` | 1e-9 · Σ \|i\| + 1e-15 A |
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

## Mutation tests

[cargo-mutants](https://github.com/sourcefrog/cargo-mutants) changes the source in one place
(mutant) and runs the tests. A mutant that no test notices shows a gap. State:
[MUTATION_BASELINE.md](MUTATION_BASELINE.md). Needs `bash` and
`cargo install --locked cargo-mutants --version 27.1.0`.

```sh
scripts/mutants.sh --spread --shard 1/50 lohuwika-math   # sample: every 50th mutant
scripts/mutants.sh --shard 0/54 lohuwika-math            # block 0 of 54
python scripts/mutants-summary.py target/mutants/*/outcomes.json
python scripts/mutants-compare.py old/outcomes.json new/outcomes.json
```

Each mutant runs the fast tests of the whole workspace, release profile without LTO. About
35 s per caught and 85 s per missed mutant on 8 cores; all 25 938 mutants: about 500 hours.
So run samples or shards.

| Count | Meaning |
|---|---|
| caught | a test failed: good |
| missed | all tests passed: gap, or the change makes no difference |
| unviable | does not compile: no statement |
| timeout | tests hang, for example an endless loop: counts as found |

- **Replace old tests** only if the new tests catch at least as many mutants: same source, same
  shards, before and after, `mutants-compare.py` shows nothing under "only A". The rules of
  [WORKFLOW.md](WORKFLOW.md#test-manipulation-is-forbidden) stay.
- **CI:** `.github/workflows/mutants.yml` takes the next shards on `dev`. Core crates
  (`lohuwika-core`, `lohuwika-spice`, `lohuwika-math`, `lohuwika-cosim`) every night, once around in
  9 nights. All others every Saturday, once around in 7 weeks. Reports as artifacts. A missed
  mutant never fails a job, a failing baseline test does. The schedule starts only when the
  file is on `main`.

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
