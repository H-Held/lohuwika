# 222 - Progress

Updated: 2026-12-25 23:10 UTC

## State

- Importer (`import/elements.rs`) and part builder (`parts/build.rs`): `nbv` defaults to `n`;
  `nbv` <= 0 is `E0545 diode <model>: nbv must be > 0`. `D_PARAMS` has `nbv`. Engine unchanged
  (it already used `nbv`).
- SPEC 9.2, `crates/README.md`, CHANGELOG written.

## Next step

- ngspice 47 reference (`.dc`, 21 points), test `crates/lohuwika-cli/tests/diode_nbv.rs`.

## Decisions and assumptions

- 2026-12-25: no change in `lohuwika-core` (325 and 223 hold locks there). The check of `nbv`
  sits in the importer and the part builder, where the model name is known.
- 2026-12-25: reference data in `crates/lohuwika-cli/tests/data/diode_nbv/`, not in the
  protected `tests/oracle/`: ticket says "offline CSV in test folder", `Decision: none`, and
  223 did the same with its ngspice values. The limit 1e-6 of R2 is in the reference file.
- 2026-12-25: ngspice temperature 26.826895261 degC, not 26.82685: ngspice 47 `const.h` has
  `CONSTboltz 1.38064852e-23`, `CHARGE 1.6021766208e-19`, so kT/q = 0.02585 V at 299.976895 K.
  26.82685 degC would give 1.7e-7 less, up to 4e-6 in the current at 25 Vt.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
