# 049 - Summary

## Result

`lohuwika layout hf <board> --freq <list>`: PEEC current distribution per frequency in the new module
`crates/lohuwika-layout/src/peec/` (`mod.rs` network and solve, `partial.rs` partial inductances, `dense.rs` complex
`L D Lᵀ`, LU, Cholesky and condition estimate). Config `[hf] peec_grid_mm`. Errors E0950 to E0952. Docs:
`docs/api/layout.md`, section "Tool `hf`". Version impact: Y.

## Decisions

- 2026-12-26: Segments = the conductances of `dc` (bar h x h x t from cell centre to cell centre), same resistance:
  f -> 0 equals `dc`. Frequency 0 runs `dc::solve` on the PEEC grid, no inductance matrix.
- 2026-12-26: Own partial-inductance formulas (Hoer-Love closed form of the squares, piecewise Gauss sums over the
  trapezoid density of the heights, multipole series beyond 10 sizes; vias: Grover filaments). 178 has a similar
  file that was not on dev; a cleanup can merge them.
- 2026-12-26: Condition number of the partial inductance matrix L (1-norm, Hager-Higham), not of R + jωL: R > 0
  keeps the condition of Z far below 1e12. Not positive definite in floating point: `cond inf`.
- 2026-12-26: Memory = L packed + max(Cholesky of L, Z packed complex + node matrix full complex), limit 4e9 bytes.
  First check from the copper area before any grid (C7: no raster of 1e8 cells), second with the real counts. Hint:
  grid scaled with the fourth root, rounded up to 0.01 mm.
- 2026-12-26: Copper without a sink carries no current (as `dc`), no eddy currents. Parts stay resistors.
- 2026-12-26: Units mA, mV, because the layout JSON writes 4 decimals. New code E0952 (unreadable `--freq`, more than
  1000 frequencies), not named in the ticket. `hf` without `--freq`, `--freq` with another tool: E0706, exit 2.
- 2026-12-26: `return_paths` on a 0.4 mm board: on 1.6 mm with 1 mm strips only 87 % return under the track at
  10 MHz (weak coupling, physics). 0.4 mm: DC 74 %, 10 MHz 94 %.
- 2026-12-26: "2 mm apart" of `two_bars` read as the gap (3 mm between centre lines).
- 2026-12-26: Limits of the ticket in `tests/data/hf_limits.txt`, not in the protected `tests/oracle/` (as 222).
- 2026-12-26: `dc/mod.rs` only got `pub(crate)` on `paint`, `Painted`, `GroupKind`, `via_span`, `root` (178 and 037
  change that file too).

## Rejected approaches

- 16 x 16 Gauss sum over both thicknesses: wrong where layers overlap (kink at height 0), L lost positive
  definiteness at 10 um.

## Tests

- eval C1 to C16 in `crates/lohuwika-layout/tests/hf.rs` (14 tests, 2 in `speed_medium`), CLI
  `hf_through_the_cli`, doc test `doc_covers_the_hf_tool_and_its_codes`, unit tests of `peec`.
- C1: 16.17 nH vs Ruehli 16.15 nH. C5: 94 % under the trace at 10 MHz. C7: stops in 3 ms.
- C3, C11, C13, C16 by temporary code changes (reverted): all mutual 0 fails c1, c2, c5_c12, c8 and the decade test;
  no mutual between layers fails c5_c12, c8, decade; imaginary part dropped fails c5_c12; wall clock in the output
  fails c9_c15.
- Time classes (release, median of 3): c9_c15 3.2 s and the decade test 6.9 s `speed_medium`; others at most 1.5 s.
- Time per frequency, 977 segments, release, one core: median of 5 runs 1.88 s (1.78 to 2.99 s).
- `flock ... cargo test --workspace --release --locked --no-fail-fast` on 536b85af (dev merged): 3699 passed,
  4 failed, 21 ignored. The 4 are the known browser tests of `lohuwika-layout --test field` (no headless
  Chromium here, accepted by Dennis). Required tests (all of `lohuwika-layout`) are in that run.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`: clean.
  `cargo deny check`: advisories ok, bans ok, licenses ok, sources ok.
- Windows not tested locally; CI runs Windows.

## Test changes

TC-049-1, TC-049-2: the layout tool list of `unknown_tool_is_an_error` and `kelvin_through_the_cli` gets `hf`.

## Open points

- 080 needs "PEEC RLC network": `hf` gives R and partial L; capacitance is not built. 080 set to ready,
  it adds C if needed.

- Speed: the node matrix needs one solve per node; `W = L⁻¹Aᵀ` with forward solves only would halve it.
- Capacitance to the plane, export of reduced models (080, ENG-08), eddy currents in copper without a sink.

Last complete PROGRESS.md: commit b3551830.
