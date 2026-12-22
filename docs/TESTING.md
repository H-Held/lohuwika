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

13 tests are `#[ignore]`. The tests that compare with C++ binaries are described
in [RUST_MIGRATION.md](RUST_MIGRATION.md#using-the-c-reference-after-r4). The
KiCad DRC tests need `kicad-cli`. The co-simulation test against a real
endpoint needs env `LOHUWIKA_EMU` (path of a `lohuwika-emu` binary); the ESP32-S3
test (C16 of LoHuWiKa#057, `speed_slow`, Linux) also needs `LOHUWIKA_EMU_ROOT`, a
lohuwika-emu checkout with `downloads/` (QEMU and the built examples):
`cargo test --release -p lohuwika-cli --test cosim -- --ignored`. The 3 tests of
`examples/esp32-demo` with its firmware (LoHuWiKa#058) need the same:
`cargo test --release -p lohuwika-cli --test esp32_demo -- --ignored`.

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
