# 222 - Summary

## Result

- Diode `nbv` defaults to `n`, as in ngspice (`diosetup.c`), in netlist `.model d` and in
  library parts (R1). Importer `crates/lohuwika-spice/src/import/elements.rs`, part builder
  `crates/lohuwika-spice/src/parts/build.rs`. `D_PARAMS` (`part/spec.rs`) takes `nbv`.
- `nbv` <= 0 (also NaN): `E0545 diode <model>: nbv must be > 0`, exit 1. Netlist:
  `t.cir:<line>: error E0545: diode dn: nbv must be > 0`; part:
  `<part file>:<line>:<col>: error[E0545]: diode x1: nbv must be > 0` (item name).
- No change in `lohuwika-core`: the engine already used `nbv` (knee as ngspice `dioTemp`).
- Docs: `library/SPEC.md` 9.2 row and default sentence, `crates/README.md`, CHANGELOG
  (Added, Changed), `docs/TEST_PAIRS.md` row E0545 (R4).
- `library/parts/generic_led.toml` sets `nbv = 1` and keeps its results bit for bit.

## Decisions

- 2026-12-25: no core change; 325 and 223 hold locks on `sim/`. The check sits where the
  model name is known.
- 2026-12-25: reference data in `crates/lohuwika-cli/tests/data/diode_nbv/`, not in the
  protected `tests/oracle/`: the ticket says "offline CSV in test folder", `Decision: none`,
  as 120 and 223. The limit 1e-6 of R2 is read from the reference file, not a literal in code.
- 2026-12-25: ngspice `.temp` = `tnom` = 26.826895261 degC, not 26.82685 (the ticket's
  assumption): ngspice 47 `const.h` has k = 1.38064852e-23, q = 1.6021766208e-19, so kT/q =
  0.02585 V at 299.976895261 K. 26.82685 would cost up to 4e-6 at 25 Vt.
- 2026-12-25: ngspice gmin stays at its default 1e-12 S; the engine gives the same currents.
- 2026-12-25: `generic_led` sets `nbv = 1`. With `nbv = n` and `n_ideality` = 10 (its max) the
  knee lies below 0 V and the run stops (`library_parts`
  `ctl234_c03_every_limit_of_every_parameter_and_drive` failed). Its knee need not follow the
  forward ideality. So in the library no result changes; only netlists and project parts with
  `n` != 1, `bv` and no `nbv` change (CHANGELOG).
- 2026-12-25: merged without the 4 `lohuwika-layout --test field` browser tests (`no headless
  browser`): no Chromium here, as 135, 189, 209, 211 (Dennis, 2026-12-21). CI has Chrome.

## Tests

- New `crates/lohuwika-cli/tests/diode_nbv.rs`, data `tests/data/diode_nbv/` (`knee.cir`,
  `knee.ngspice.txt`, `gen_ngspice.sh`, part library `lib/` with `generic_test_zener`):
  - C1: two models (`n=2 bv=5` without `nbv`; `n=1.2 nbv=1.7 ibv=5m`), `.dc` -4.5 to -5.5 V,
    21 points, ngspice 47: largest deviation 4.2e-10 relative (CSV digits), limit 1e-6.
  - C2: `dz` with `nbv=1` misses 20 of 21 points (not -bv, where both carry ibv by the knee).
  - C8: without `nbv` equals `nbv=2` byte for byte, differs from `nbv=1`; failed before.
  - C3 part: `n=1` without `nbv` equals `nbv=1`. C5: `nbv=0`, `-1`, without `bv`, part `nbv=0`.
  - C6: part `nbv` 2 and 1.5 equal the netlist model, part `nbv=1` differs; docs list `nbv`.
  - C7: copy of SPEC with a broken link: `broken_links` names it.
- `flock ... cargo test --workspace --release --locked --no-fail-fast -j 4` at 924ea6e0
  (only tickets/decisions changed after): 3535 passed, 4 failed (the field.rs browser tests
  above), 20 ignored. Golden 73/73 within this run.
- C4: `git diff origin/dev -- engine-golden` and the oracle folders: empty.
- fmt, clippy `-D warnings`, `cargo deny check`: ok. libcheck: `checked 62 files: 0 errors,
  0 warnings`.

## Test changes

None.

## Open points

- None. Temperature of `bv` stays with 218.

## Version impact

Y. Last complete PROGRESS.md: dcb01b9a.
