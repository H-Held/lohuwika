# 236 - Summary

- Result: library part `generic_solar_panel`: single-diode model from `voc`, `isc`, `vmp`, `imp` with irradiance and cell temperature as
  drives, feature `shading` with bypass diodes, all signals of the ticket. Docs: [solar-panel.md](../../../docs/parts/solar-panel.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/236-solar-panel/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | relations of the module values are `[[limits]]` with constant bounds: E1472 with a name like `vmp_below_voc`, before the run, no result | an existing code and no change of the engine; the bounds cannot be ranges |
| 2026-12-23 | a third relation: the series resistance from the formula must not be negative | else `vmp` and `imp` would silently not be met |
| 2026-12-23 | `I0 = (isc - voc / r_sh) / (exp(voc / a) - 1)`, with the shunt current at `voc` | the curve then goes exactly through `voc`; the ticket allowed to leave it out |
| 2026-12-23 | `cells_per_substring` (20) replaces `cells_series` always, not only with `shading` | the number is then divisible by 3 without a check; one model for both cases |
| 2026-12-23 | always three substrings; `shading` adds the bypass diodes and the effect of the drives `shade_1` to `shade_3` | without shade the sum is the same as one diode model |
| 2026-12-23 | new parameters `i_s_bypass`, `r_bypass` | all constants adjustable (R2) |
| 2026-12-23 | the diode current is written as `isc * exp(x)`, a straight line above 148 * `isc` | no overflow while the solver iterates |
| 2026-12-23 | `eg` has the unit `1` | the part format has no unit eV |
| 2026-12-23 | `i_ph`, `i_diode`, `i_shunt` are means of the substrings; `n_bypass` counts diodes above 1 % of `isc` | the ticket does not define them with shade |
| 2026-12-23 | tests in `tests/solar_panel.rs`, data in `tests/data/solar_panel/`, not in `sources.rs` and `data/sources/` | 016, 235 and 237 run at the same time; no merge conflicts |
| 2026-12-23 | new `tests/support/part_file.rs`; 235, 234 and 015 have the same file, byte for byte | the generated test of C3 is the same for all parts |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test solar_panel` (all checks; C3 is `speed_medium`: 34 runs, median 4.2 s) | 14 passed; 0 failed |
| `lohuwika library-test library/` | 70 passed, 0 failed, 0 parts skipped, 0 parts without test |
| `lohuwika-libcheck check --deny-warnings library/` | 45 files: 0 errors, 0 warnings |
| `cargo test --release -p lohuwika-cli` for `library_parts`, `loads`, `stimulus`, `part_limits`, `state_machines`, `test_pairs`, `docs_commands` | 152 passed; 0 failed; 0 ignored |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` with `skip_list_is_valid` | 320 passed; 0 failed; 2 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| full local run after the merge of `dev` | 2933 passed 0 failed 17 ignored (batch of 282 280 236 014 016) |

## Test changes

None.

## Not verified, open points

- C34 asks for a text in the style of E0206. The part gives E1472:
  `library/parts/sources/generic_solar_panel.toml:<line>:<col>: error[E1472]: generic_solar_panel: limit 'vmp_below_voc': min must not be above max`.
- C3: a limit of `voc`, `isc`, `vmp`, `imp`, `n_ideality`, `cells_per_substring` or `r_sh` alone often does not fit the
  other values. The test sets fitting other values for 9 of the 34 runs.
- Very many volts per cell (1500 V with 3 cells) give E0211 for `rseries1` instead of a clear text.
- The highest power lies 0.17 V beside `vmp` with the default values: the closed form puts the curve through
  `vmp` and `imp` but not its maximum.
- C1 asks for 8 ids of the sources; this ticket adds one of them. It has no CSV file.
- The guard `skip_list_is_valid` needs no new line: parts below `library/parts` are only in the cases `library .`,
  which it already leaves out.
- `library_parts.rs` lists the folders `parts`, `parts/loads` and `parts/noise` by name in
  `parts_by_kind`. The new folder `parts/sources` is checked by `library_reference_tests` only. Not changed here.
- 235 adds the same line `parts/sources/*.toml` to `library/library.toml`.
- Not run here: `cargo deny check` (no new dependency), Windows (only by CI).
