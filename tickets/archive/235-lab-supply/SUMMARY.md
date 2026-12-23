# 235 - Summary

- Result: library part `generic_power_supply_lab` with the drives `v_set`, `i_limit` and `enable`, soft current limit, slew rate,
  optional sink current and all signals of the ticket. Docs: [lab-supply.md](../../../docs/parts/lab-supply.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/235-lab-supply/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | current source with a rounded corner (`cc_knee`) instead of a state machine for CV and CC | converges in all 336 tried operating points; never above `i_limit` |
| 2026-12-23 | `slew_rate` in V/s, default 10 kV/s = 10 V/ms | the part format has no unit V/ms |
| 2026-12-23 | the last 10 mV of a voltage change are an exponential | a hard stop has no derivative; the operating point is then not found |
| 2026-12-23 | with `enable` 0 the set voltage goes to 0, the next start is a ramp from 0 V | the ticket leaves it open; no voltage jump at the output |
| 2026-12-23 | `c_out` lies across the terminals, `i_out` contains its current | as in a real supply; the check of the limit (C6) uses constant loads |
| 2026-12-23 | `mode` is 1 also while the supply sinks | the ticket has only 0, 1 and 2 |
| 2026-12-23 | tests in `tests/lab_supply.rs`, data in `tests/data/lab_supply/`, not in `sources.rs` and `data/sources/` | 016, 236 and 237 run at the same time; no merge conflicts |
| 2026-12-23 | new `tests/support/part_file.rs`; 234, 236 and 015 have the same file, byte for byte | the generated test of C3 is the same for all parts |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test lab_supply` (C1, C3 to C11, C47, C50, C51, off and on) | 14 passed; 0 failed |
| `lohuwika library-test library/` | 69 passed, 0 failed, 0 parts skipped, 0 parts without test |
| `lohuwika-libcheck check --deny-warnings library/` | 45 files: 0 errors, 0 warnings |
| `cargo test --release -p lohuwika-cli --test library_parts --test loads --test stimulus --test test_pairs --test docs_commands` | 39, 20, 42, 3 and 7 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` with `skip_list_is_valid` | 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| full local run after the merge of `dev` | 2860 passed 0 failed 17 ignored (batch of 286 030 234 015 235) |

## Test changes

None.

## Not verified, open points

- C1 asks for 8 ids of the sources; this ticket adds one of them. It has no CSV file.
- The guard `skip_list_is_valid` needs no new line: parts below `library/parts` are only in the cases `library .`,
  which it already leaves out.
- `library_parts.rs` lists the folders `parts`, `parts/loads` and `parts/noise` by name in
  `parts_by_kind`. The new folder `parts/sources` is checked by `library_reference_tests` only. Not changed here.
- A load that forces a current above the limit drives the output below 0 V: no protection diode. Documented.
- Not run here: `cargo deny check` (no new dependency), Windows (only by CI).
