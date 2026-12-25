# 222 - Progress

Updated: 2026-12-25 23:35 UTC

## State

- Importer (`import/elements.rs`) and part builder (`parts/build.rs`): `nbv` defaults to `n`;
  `nbv` <= 0 is `E0545 diode <model>: nbv must be > 0`. `D_PARAMS` has `nbv`. Engine unchanged
  (it already used `nbv`).
- SPEC 9.2, `crates/README.md`, CHANGELOG written.

- ngspice 47 reference `crates/lohuwika-cli/tests/data/diode_nbv/knee.ngspice.txt` (`.dc`,
  21 points, two models), test `crates/lohuwika-cli/tests/diode_nbv.rs`: largest deviation
  4.2e-10 relative (CSV digits), limit 1e-6.
- `generic_led` sets `nbv = 1`.

## Next step

- Full test run (queued behind the machine lock), then merge.

## Decisions and assumptions

- 2026-12-25: no change in `lohuwika-core` (325 and 223 hold locks there). The check of `nbv`
  sits in the importer and the part builder, where the model name is known.
- 2026-12-25: reference data in `crates/lohuwika-cli/tests/data/diode_nbv/`, not in the
  protected `tests/oracle/`: ticket says "offline CSV in test folder", `Decision: none`, and
  223 did the same with its ngspice values. The limit 1e-6 of R2 is in the reference file.
- 2026-12-25: ngspice temperature 26.826895261 degC, not 26.82685: ngspice 47 `const.h` has
  `CONSTboltz 1.38064852e-23`, `CHARGE 1.6021766208e-19`, so kT/q = 0.02585 V at 299.976895 K.
  26.82685 degC would give 1.7e-7 less, up to 4e-6 in the current at 25 Vt.

- 2026-12-25: `generic_led` sets `nbv = 1`. With the new default `nbv = n` and `n_ideality` = 10
  (its max) the knee lies below 0 V: `diode breakdown knee voltage not positive`
  (`library_parts` `ctl234_c03_every_limit_of_every_parameter_and_drive` failed). A reverse
  knee that follows the forward ideality is no better model for an LED; the part keeps its
  results bit for bit and its version.
- 2026-12-25: gmin stays at the ngspice default 1e-12 S: the engine gives the same currents
  as ngspice with it (with gmin = 0 ngspice differs by 4.5e-12 A at -4.5 V).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test diode_nbv` | `test result: ok. 9 passed; 0 failed` |
| `cargo test --release -p lohuwika-cli --test led_lamp_pot --test library_parts --test library_data` | ok, 26 + 4 + 41 passed |
| `cargo test --release -p lohuwika-spice -p lohuwika-libformat` | all ok |
| fmt, clippy `-D warnings`, `cargo deny check`, libcheck `--deny-warnings library/` | ok; `checked 62 files: 0 errors, 0 warnings` |

## Test changes

None.

## Open problems
