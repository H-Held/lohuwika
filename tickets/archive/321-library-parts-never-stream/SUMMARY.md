# 321 - Summary

- Result: runs with library parts hand their rows on one by one, as runs without them, with the same results; only parts with
  `[[power_states]]` keep all rows. `--record checks` has a column with 0 for a measured net at ground.
  Docs: [table-file.md](../../../docs/api/table-file.md).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/321-library-parts-never-stream/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the question is now whether a part has `[[power_states]]` (`PowerPart::has_states`) | only these give time and energy per state, which need all rows. A part with only `[power]` and `[[peaks]]` streams now too; its results stay the same. The docs say `[[power_states]]` |
| 2026-12-23 | the notice of `--record none` about power states uses the same question | it had the same fault: it came with every library part |
| 2026-12-23 | with `--window` or `--record checks` the notice `... needs the whole run` comes now also with library parts | it is the documented notice for `duty`, spectra and `.fft`; before, library parts hid it |
| 2026-12-23 | `--record checks`: a column for each measured net at ground, by its name; none for net 0 | R3; other shorted nets still count with their first name |
| 2026-12-23 | 314 is merged into this branch | streaming makes the time in `Table::push_row` visible; without that fix three new tests fail |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli`, fast tests, all files | 1624 passed; 0 failed |
| `--test library_streams` again after its first test got fewer runs | 5 passed; 0 failed |
| `--test library_streams` with the old `record_cmd.rs` | 4 of 5 fail: peak memory 116.9 MB, 11.6 MB without the part; no repeated run; notice of `--record none`; no column `v(x1.t_rise)`. The comparison of the rows passes, as it must |
| `--test library_streams` with the new `record_cmd.rs` and the old line in `Table::push_row` | 3 of 5 fail: `v(x1.t_rise)` has the time |
| old and new program, 11 netlists with 29 sets of options: CSV, binary, messages, exit code, JSON and HTML report | 319 runs: no value, message or exit code differs, except the wanted changes: 8 times one more column with 0 (`--record checks`), the notice of `--record none` gone, the notice `needs the whole run` new |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| full local run | 3463 passed 0 failed 17 ignored (batch of 317 318 319 320 321) |

## Test changes

None, only new tests.

## Not verified, open points

- A run without `--window`, `--record`, `.step`, `--mc` or `--wc` still keeps all rows as samples when it has a library part (or a
  `.meas`): `plain` in `lib.rs`. That is outside of `record_cmd::streams` and not changed.
- Not run here: the full run, `speed_medium`, `speed_slow`, `cargo deny check`, Windows. The new tests compare no paths; the
  memory test is for Linux only.
