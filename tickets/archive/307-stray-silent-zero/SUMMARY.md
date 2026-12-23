# 307 - Summary

- Result: `generic_inductor_coupled` has `l_vs_current`, so its gap field counts (22147.4789 µV instead of 205.8846 µV). A gap without
  its data gives a warning with the missing key. `--sim` without a slope is E0712 with the column, for `stray` and `loops`.
  Docs: [layout.md](../../../docs/api/layout.md#tool-stray-stray-field-of-inductors-lohuwika110).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/307-stray-silent-zero/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `l_vs_current` 3 / 2.9 / 2.8 / 2.4 / 1.8 uH at 0 / 7 / 10 / 13 / 17 A | assumed round values, marked so in the part, not from a data sheet. 3 uH is the `inductance` of the part, 10 A its rated current, the shape is about that of `generic_inductor_gapped_ferrite`. Only the value at 0 A counts for the field |
| 2026-12-23 | a warning, not a finding | `eval.md` C2. `--strict` does not react to it |
| 2026-12-23 | also a warning without `gap_position` or `gap_width_mm` | the field is lost in the same way. A width of 0 and `none` are no gap |
| 2026-12-23 | only `time` and the columns of a `current_signal` must be finite | other columns are not used |
| 2026-12-23 | a constant current stays a slope of 0 | it is a valid result |
| 2026-12-23 | a slope too large for a number is E0712 too | it would be no number in the answer |
| 2026-12-23 | the part is version 0.1.1 | its data changed |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test loops --test stray`, old code and part | 41 passed; 5 failed, all new tests |
| the same with the new part and only the old `stray.rs` | both tests of the warning fail: no warning |
| `cargo test --release -p lohuwika-layout` without medium and slow | 291 passed; 4 failed. 4 tests of `field.rs` need a browser and fail here, as before. |
| `lohuwika-cli`: `layout_cli`, `test_pairs`, `docs_commands`, `inductor_docs`, `coupled_inductor` | 37 passed; 0 failed |
| `lohuwika-core --test inductor_types`, `lohuwika-libcheck` without medium and slow | 15 passed; 0 failed. 215 passed; 0 failed; 2 ignored |
| `lohuwika-libcheck check --deny-warnings library/` | checked 58 files: 0 errors, 0 warnings |
| `lohuwika library-test library --part generic_inductor_coupled` | 2 passed, 0 failed |
| clippy, whole workspace | clean |
| full local run | 3368 passed 0 failed 17 ignored (batch of 300 303 305 306 307) |

## Test changes

None.

## Not verified, open points

- The curve of the coupled inductor is an assumption. No measurement or data sheet was compared.
- The field model itself was not checked again. 22147 µV is the value of the model, not a measurement.
- With a `current_signal` in no entry, `--sim` is still read and not used, without a message (as before).
