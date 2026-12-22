# 220 - Progress

- State: done on the branch. Next: CI green, then merge.
- How: the netlist keeps `{...}` of the signal place and only replaces parameters. `measure/formula.rs` holds the expression and its signals. `evaluate` and `Stream` use the same code.

## Decisions and assumptions

- 2026-12-22: E0530 only when the window uses the sample (its neighbours included). Reason: `{1/v(a)}` with `from`/`to` in a good range must work.
- 2026-12-22: E0530 gives no table. With `--mc`/`--wc` the run counts as undefined.
- 2026-12-22: unit `V`, `A`, `W`, `Ohm`, else `-`; `integ` adds `*s`.
- 2026-12-22: `x^y` is `|x|^y`, as in B sources.
- 2026-12-22: `trig`/`targ`, `duty`, `i_step`, `i_peak` keep plain signals (not in R1).

## Tests

- `cargo test --locked -p lohuwika-spice`: 240 passed, 0 failed.
- `cargo test --locked -p lohuwika-cli` without the 4 browser tests: 657 passed, 0 failed, 8 ignored.
- First run failed at the linker (`Bus error`): `/tmp` full. Repeated with `TMPDIR` on disk.

## Open problems

None.

- 2026-12-22: an expression never gives `-0` (`f64::max` may return either zero); test `zero_has_no_sign`.
