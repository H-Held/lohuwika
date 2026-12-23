# 234 - Summary

- Result: new parts `generic_lamp_incandescent` and `generic_potentiometer`; `generic_led` with `datasheet_point`, `thermal` and signals;
  `generic_led_strip` with the drive `dim` and signals. Docs: [led-lamp-potentiometer.md](../../../docs/parts/led-lamp-potentiometer.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/234-led-lamp-potentiometer/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `generic_led` is a `subcircuit`; the features are voltages in series with the old diode, shorted when off | an element value cannot depend on a feature; another `i_s` is the same as a constant voltage |
| 2026-12-23 | with the subcircuit the short names `is`, `n`, `rs` of `X1 a 0 generic_led is=...` are E0201 now | only `primitive` parts have them; the ticket wants the change of the kind; written in the changelog |
| 2026-12-23 | new parameter `t_junction` (1 ms) for the junction temperature | without a time constant the operating point of a thermal runaway is not found |
| 2026-12-23 | above 300 degC the forward voltage falls no further | else a runaway ended in a result with a negative current |
| 2026-12-23 | `min` of `v_reverse_max` 1 V instead of 0.1 V | from 0.1 to 0.7 V the engine refused the diode with E0211 before too; C3 runs every limit |
| 2026-12-23 | `taper` is an integer 0, 1, 2 instead of an `enum` | expressions of a part cannot read an `enum`; the engine was not changed. `taper=square` is E0210 (C40) |
| 2026-12-23 | the lamp keeps the rise above the ambient temperature as its state | the solver starts at 0, so with a cold and not with a 0 K filament |
| 2026-12-23 | C6 has the text `.probe: expected v(net) or i(name)` | `.probe` knows no `s(...)` at all (open point of 011) |
| 2026-12-23 | tests in `tests/led_lamp_pot.rs`, data in `tests/data/led_lamp_pot/`, not in `controls.rs` and `data/controls/` | 015 runs at the same time; no merge conflicts |
| 2026-12-23 | new `tests/support/part_file.rs`; 235, 236 and 015 have the same file, byte for byte | the generated test of C3 is the same for all parts |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test led_lamp_pot` (all checks; C3 is `speed_medium`: 51 runs, median 4.6 s) | 26 passed; 0 failed |
| `lohuwika library-test library/` | 73 passed, 0 failed, 0 parts skipped, 0 parts without test |
| `lohuwika-libcheck check --deny-warnings library/` | 46 files: 0 errors, 0 warnings |
| C2 with `lohuwika-libcheck check` on a copy with the id `servo_vendor_x` | E0010, exit code 1 (the test uses `library-test`) |
| `cargo test --release -p lohuwika-cli` for `library_parts`, `loads`, `stimulus`, `part_limits`, `state_machines`, `test_pairs`, `docs_commands` | 152 passed; 0 failed; 0 ignored |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` with `skip_list_is_valid` | 320 passed; 0 failed; 2 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| 199 further operating points of the three new or changed models (script not kept) | the operating point was found in all; with a large LED current only the known limit E1470 of the pin |
| full local run after the merge of `dev` | 2860 passed 0 failed 17 ignored (batch of 286 030 234 015 235) |

## Test changes

None.

## Not verified, open points

- **Transients with `generic_led` or `generic_led_strip` are not bit for bit the old ones.** The signals and the drive
  are unknowns of the solver, so it stops its iterations at slightly other values. Compared with the old files: `.op` the
  same digits, `.dc` up to 1.2e-16 A, a pulse on two LEDs up to 1.4e-6 V, a pulse on a strip up to 1e-8 V and 1e-7 A. The
  error of the solver itself in the pulse circuit is 5.7e-3 V (against `reltol=1e-9`), for the old part too. Signals in
  these parts are not possible without this. The old reference tests pass with their tolerances.
- C1 asks for 7 ids of the family; this ticket has 4 of them.
- The guard `skip_list_is_valid` needs no new line: parts below `library/parts` are only in the cases `library .`,
  which it already leaves out.
- `library_parts.rs` lists the folders `parts`, `parts/loads` and `parts/noise` by name in
  `parts_by_kind`. The new folder `parts/controls` is checked by `library_reference_tests` only. Not changed here.
- With `datasheet_point` or `thermal` the breakdown voltage moves by the same voltage as the forward voltage.
- 015 adds the same line `parts/controls/*.toml` to `library/library.toml`.
- Not run here: `cargo deny check` (no new dependency), Windows (only by CI).
