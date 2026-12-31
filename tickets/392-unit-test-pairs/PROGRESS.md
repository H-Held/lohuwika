# 392 - Progress

## State

- Written, reviewed by an independent agent, findings fixed: cli, core and math, layout, libformat, spice, and mcp with route, cosim, trace, libcheck.
- Method of the review (R6): every new test read, expected values calculated again, about 1400 changes of the product code, one active at a time.
  A second independent agent reviewed the last tests and everything the fixes added or removed: 2 weak, 1 repeated, 0 wrong.
- Bugs found: 393 (skipped corners of pulses), 394, 395, 397; an old flaky test: 396.
- R2: old valid-input tests of core and math compared one by one; the other crates by reading, with a random sample of 40 checked again: no gap.
- Open: full test run without other load, merge.

## Modules without own unit tests (R1)

| Module | Why not |
|---|---|
| cli `lib.rs`, `main.rs`, `bin/lhw.rs`, `old_name.rs` | command line, checked by the tests of the programs |
| cli `apply_cmd.rs`, `interrupt.rs`, `layout_cmd.rs`, `op_cmd.rs`, `power_cmd.rs`, `route_cmd.rs`, `shoot_cmd.rs`, `steady_cmd.rs` | errors and limits have exact tests in `crates/lohuwika-cli/tests/` and `crates/lohuwika-mcp/tests/layout_apply.rs` |
| cli `heap.rs` | one call of the operating system, no result to check |
| core `comm.rs`, `error.rs`, `linear_exact.rs`, `stepwise.rs`, `stepwise/pins.rs`, `monitor/i2c.rs` | `crates/lohuwika-core/tests/` and `power_monitor_i2c.rs` check every error text |
| core `compiled/code/whole.rs`, `compiled/reuse.rs`, `plan_kernel.rs` | bit equality with the interpreter is checked by the tests of `run.rs`, `step_cmd.rs`, `batched_plan.rs`, `sparse_plan.rs` |
| core `hb/stability.rs` | stable, unstable and unknown: `harmonic_balance.rs` |
| core `circuit/mod.rs`, `shooting/auto.rs` | changed by 200 now; tests in `crates/lohuwika-core/tests/` |
| math `aor/`, `fdlibm/` (except `expm1.rs`), `lib.rs` | every function against reference values and special values in `crates/lohuwika-math/tests/` |
| layout `ipc2221.rs`, `lib.rs` | formula in `tests/dc_ipc.rs`; errors in the tests of the tools |
| layout `peec/mod.rs` | changed by 047 and 080 now; E0902 has no test |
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
| layout `peec/mod.rs`: E0902 | file changed by 047 and 080 now; possible with a segment without resistance and inductance |
| mcp `live_board.rs`: `cannot read the copy` | needs a KiCad that writes an unreadable copy |
| spice `import/elements.rs`: `expected four nodes and a gain`; `parts/machine.rs`: unknown variable of an action | refused before by the reader and by the library check |
