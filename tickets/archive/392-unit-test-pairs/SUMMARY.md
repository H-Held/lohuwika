# 392 - Summary

- Result: 794 more tests, nearly all unit tests, for modules that had few or none. Valid input with a value known from outside the code, and invalid input or a limit with the exact text. No change of the programs.
- Merged into: dev. Version impact: Z (as 373; the ticket said "none").
- Last complete progress: commit `b997fa6b`.

## Review (R6)

- Independent agents, no authors: every new test read, expected values calculated again, about 1400 changes of the product code, one active at a time.
- Weak and repeated tests fixed; a few harmless repetitions kept on purpose. Wrong expected values: 0.
- A second independent agent reviewed the last tests and all fixes: 2 weak, 1 repeated, fixed.
- R2: old tests with only valid input compared with their partners, a random sample of 40 checked again: no gap.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked` at `b997fa6b` (Windows, local) | 5405 passed, 1 failed (see below), 25 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | ok |
| CI 53079651433 at `b997fa6b` | Linux, Windows, cargo deny: success |
| C5: `git diff dev -- crates` | only test code |

Failed locally: `t390_a_run_that_hangs_tells_where_it_stood` (old test of 390) with `no connection`. Alone 5 of 5 and in the whole program `cosim` 4 of 4 runs passed, and it passed in CI. Note in 390.

## Test changes

None. After the merge of `dev` the new tests follow changed internal names (`board::written`, field `trace`); expected values are the same.

## Bugs found

393 (skipped corners of pulses), 394 (versions), 395 (digits of `calc`), 397 (hot fuse at the start). Tests that need luck: 396, 398. All are done.

## Modules without own unit tests (R1)

| Module | Why not |
|---|---|
| cli `lib.rs`, `main.rs`, `bin/lhw.rs`, `old_name.rs` | command line, checked by the tests of the programs |
| cli `apply_cmd.rs`, `interrupt.rs`, `layout_cmd.rs`, `op_cmd.rs`, `power_cmd.rs`, `route_cmd.rs`, `shoot_cmd.rs`, `steady_cmd.rs` | errors and limits have exact tests in `crates/lohuwika-cli/tests/` and `crates/lohuwika-mcp/tests/layout_apply.rs` |
| cli `heap.rs` | one call of the operating system, no result to check |
| core `comm.rs`, `error.rs`, `linear_exact.rs`, `stepwise.rs`, `stepwise/pins.rs`, `monitor/i2c.rs` | `crates/lohuwika-core/tests/` and `power_monitor_i2c.rs` check every error text |
| core `compiled/code/whole.rs`, `compiled/reuse.rs`, `plan_kernel.rs` | bit equality with the interpreter is checked by the tests of `run.rs`, `step_cmd.rs`, `batched_plan.rs`, `sparse_plan.rs` |
| core `hb/stability.rs` | stable, unstable and unknown: `harmonic_balance.rs` |
| core `circuit/mod.rs`, `shooting/auto.rs` | locked by 200 during this ticket; tests in `crates/lohuwika-core/tests/` |
| math `aor/`, `fdlibm/` (except `expm1.rs`), `lib.rs` | every function against reference values and special values in `crates/lohuwika-math/tests/` |
| layout `ipc2221.rs`, `lib.rs` | formula in `tests/dc_ipc.rs`; errors in the tests of the tools |
| layout `peec/mod.rs` | changed by 047 and 080 during this ticket; E0902 had no test here |
| libcheck `main.rs`, libformat `ctx.rs`, `diag.rs`, `part/reference_layout.rs`, `part/ratings.rs` | exact tests in `tests/cli.rs`, `tests/public_api.rs`, `tests/reference_layout.rs` and the fixtures |
| libformat `part/spec.rs` | tables only |
| mcp `main.rs`, `program.rs` | tests with real processes in `crates/lohuwika-mcp/tests/` |
| spice `asc/`, `expr/format.rs`, `expr/number.rs`, `expr/mod.rs`, `import/coupled.rs`, `diagnostic.rs`, `harmonic.rs`, `noise.rs`, `parts/view.rs`, `lib.rs` | exact tests in `import_asc.rs`, `spice_expr_errors.rs`, `netlist_k_f.rs`, `spice_import.rs`, `harmonic_balance.rs`, `noise_analysis.rs`, `library_parts.rs` |

## Branches without a test

| Place | Why |
|---|---|
| layout `scenario/mod.rs`: `no time step fits the fuses` | only reached through bug 397, tested there |
| layout `scenario/fuse.rs`: guard `x > 50` | the clamp after it gives the same result |
| layout `dc/solver.rs`: `MAX_ENTRIES` | needs about 400,000 unknowns and 320 MB |
| layout `peec/mod.rs`: E0902 | file changed by 047 and 080 during this ticket; possible with a segment without resistance and inductance |
| mcp `live_board.rs`: `cannot read the copy` | needs a KiCad that writes an unreadable copy |
| spice `import/elements.rs`: `expected four nodes and a gain`; `parts/machine.rs`: unknown variable of an action | refused before by the reader and by the library check |
