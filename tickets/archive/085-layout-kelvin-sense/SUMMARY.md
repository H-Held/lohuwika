# 085 - Summary

- Result: `lohuwika layout kelvin <board>` checks tap position, symmetry and sense pair of current shunts;
  `--suggest` writes the config entries. Docs: [layout.md](../../../docs/api/layout.md#tool-kelvin-sense-connection-of-shunts-lohuwika085),
  rule and fixes: [kelvin.md](../../../docs/layout/kelvin.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `60255aa`, `tickets/085-layout-kelvin-sense/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | shared copper (R7) = a branch of the way to a pad outside of `sense` and `meas`, or a zone over the way | the ticket does not define it; such copper can carry the load current |
| 2026-12-22 | `sense` missing: `meas` or the net tie on the pad gives the sense net | `sense` is optional in R1 |
| 2026-12-22 | `offset_pct` without sign in JSON, with sign in `kelvin_asymmetric` | baseline compare needs "smaller is better" |
| 2026-12-22 | 4 pads without hint: the two smaller pads; four equal pads: `kelvin_no_tap` | no guess |
| 2026-12-22 | no track to `meas`: warning instead of a finding | the board may not be routed yet |
| 2026-12-22 | `--suggest` leaves out references with C, L, D, F | `0.1` is also a value in uF or uH |
| 2026-12-22 | copper graph in `copper.rs` | LoHuWiKa#033 needs the same |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-layout --test kelvin` (C1 to C19, C22 to C25) | 15 passed |
| `cargo test -p lohuwika-layout --test doc` (C21, C26) | 7 passed |
| `cargo test -p lohuwika-cli --test layout_cli --test test_pairs` (C20, C24) | 11 and 3 passed |
| clippy, whole workspace | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2217 passed 0 failed 16 ignored (batch of 085 219 064 150 011) |

## Test changes

TC-085-1: [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).

## Not verified, open points

- The test boards are written by a script and were not opened in KiCad. No board of a user was checked.
- A pad counts as its box; zones are not followed.
- TI limits for the pair (gap, length, area) are the assumed values of the ticket.
