# 101 - Summary

- Result: `lohuwika layout decoupling` takes a list of supply pins per IC, measures input and output loop of buck
  converters (`[[hot_loop]]`), and compares capacitors with the reference layout in the library part of the IC
  (`--reference`, `[reference_layout]`). Docs:
  [layout.md](../../../docs/api/layout.md#hot-loops-and-reference-layout-lohuwika101),
  [SPEC 6.4](../../../library/SPEC.md#64-reference-layout-reference_layout).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/101-decoupling-reference-layout/PROGRESS.md` on the ticket branch, the commit
  before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `[[ic]]` with `ref` and `part` names the part file of an IC | explicit, no guess by the value; same form as `[[inductor]]` of 110 |
| 2026-12-23 | `pin` of a role is the pad number of the footprint; positions are footprint origins in KiCad footprint coordinates | the board knows pads, not the pins of the model |
| 2026-12-23 | no library part ships with a reference layout; test data are invented | copyright: only facts read by the user may enter |
| 2026-12-23 | the hint disappears with `--reference` | the rows and findings replace it |
| 2026-12-23 | `deviation_deg` is only a value; a capacitor on the other side than the IC is a `reference_deviation` | the part has a limit only in mm; pads on the other side are never as in the reference |
| 2026-12-23 | new finding `reference_role`: role without capacitor, unknown role, or no clear match | the ticket wants a finding and names no kind; the tool does not guess |
| 2026-12-23 | new error E1321 for a part file with an error, also without `--reference` | the hint already reads the file; the ticket names no code |
| 2026-12-23 | E1320 only for `power_pins`; other unknown pads stay E0703 | existing messages stay |
| 2026-12-23 | `caps` is one per pin in order; `shared = true` takes the nearest capacitor of the list; row names `<cap>:<REF.PAD>` | R1 leaves the form open |
| 2026-12-23 | one pair of area limits (20 and 50 mm²) for input and output loop | R2 names one pair; the output loop goes around the inductor and is often `bad` |
| 2026-12-23 | `[[hot_loop]]` is for switches inside the IC | external switches: tool `loops` |
| 2026-12-23 | with `--group`, roles without a capacitor are no finding | the others were left out on purpose |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test reference_layout` (C1 to C4, C7 to C15) | 16 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck --test reference_layout` (C5, C6) | 2 passed; 0 failed |
| `cargo test --release -p lohuwika-layout -p lohuwika-libformat -p lohuwika-libcheck -- --skip speed_medium --skip speed_slow` | 581 passed; 4 failed; 2 ignored. The 4 are the browser tests of `field.rs` (no Chromium here) |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs` | 15 and 3 passed; 0 failed |
| `layout decoupling`, program before and after, 5 boards, 6 configs, 9 option sets: output, errors, exit code, written files | 270 cases, 0 differ |
| `cargo fmt --all --check`; `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 3098 passed 0 failed 17 ignored (batch of 233 237 288 101) |

## Test changes

None.

## Not verified, open points

- The boards are written by a script and were not opened in KiCad. No board of a user was checked.
- The flip to the back is checked against a position calculated by hand, not against KiCad.
- `part.schema.json` is valid JSON; it was not run through a schema validator.
- Trial merge with 110 (683dc725), text only, not compiled: code, tests, CHANGELOG and TEST_PAIRS merge clean. `docs/api/layout.md` has 5 conflicts: exit code row, E0706 row, new error rows, config section, tool section. Keep both sides.
- No part of the library has a reference layout yet.
