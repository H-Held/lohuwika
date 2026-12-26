# 049 - Progress

Updated: 2026-12-26 UTC

## State

Tool `hf` done with tests and docs. Next: merge dev, full test run, eval, merge.

## Next step

Merge `origin/dev`, full run with flock, SUMMARY, archive, merge into dev.

## Decisions and assumptions

- 2026-12-26: Own module `peec/`; shared files (`dc/mod.rs`, `lib.rs`, `config.rs`, CLI) get only small
  hooks, because 178 and 037 change them too. `dc/mod.rs`: only `pub(crate)` on `paint`, `Painted`,
  `GroupKind`, `via_span`, `root`.
- 2026-12-26: Segments = the conductances of `dc` (bar h x h x t from cell centre to cell centre), same
  resistance, so f -> 0 equals `dc` exactly. Own partial-inductance formulas (Hoer-Love closed form of the
  squares, piecewise Gauss sums over the thickness, multipole series beyond 10 sizes) in `peec/partial.rs`;
  178 has a similar file that is not on dev yet. A later cleanup can merge them.
- 2026-12-26: Frequency 0 runs `dc::solve` on the PEEC grid (R2 edge case), no inductance matrix.
- 2026-12-26: Condition number of the partial inductance matrix L (1-norm, Hager-Higham), not of R + jωL:
  R > 0 bounds the condition of Z far below 1e12, so only L can show a bad model. Not positive definite in
  floating point: `cond inf`.
- 2026-12-26: Memory = L packed + max(Cholesky of L, Z packed complex + node matrix full complex); limit 4e9
  bytes. First check from the copper area before any grid (C7 needs no raster of 1e8 cells), second with the
  real counts.
- 2026-12-26: Copper without a sink carries no current (as `dc`), no eddy currents. Parts stay resistors.
- 2026-12-26: Units mA, mV (4 decimals of the layout JSON). New code E0952 (unreadable `--freq`, more than
  1000 frequencies). `hf` without `--freq` and `--freq` with another tool: E0706, exit 2.
- 2026-12-26: Fixture `return_paths` on a 0.4 mm board: on 1.6 mm with 1 mm strips only 87 % run under the
  track at 10 MHz (weak coupling), physics, not a bug. 0.4 mm: DC 74 %, 10 MHz 94 %.
- 2026-12-26: "2 mm apart" of `two_bars` read as gap; 3 mm between centre lines.
- 2026-12-26: Limits of the ticket in `tests/data/hf_limits.txt`, not in the protected `tests/oracle/` (as 222).

## Rejected approaches

- Gauss 16 x 16 over both thicknesses: wrong where layers overlap (kink of 1/r at height 0); L lost positive
  definiteness at 10 um. Now piecewise over the trapezoid density.
- cond of R + jωL: never above 1e12 for real copper.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test hf` | 14 passed; 0 failed |
| `cargo test --release -p lohuwika-layout` (all) | all ok except the 4 known browser tests of `field.rs` |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs` | 17 passed; 3 passed |
| `cargo clippy -p lohuwika-layout -p lohuwika-cli --all-targets --locked -- -D warnings` | clean |

Time classes (release, median of 3): c9_c15 3.2 s and the decade test 6.9 s in `speed_medium`; c4_c6 1.5 s,
c5_c12 1.5 s, others below 0.2 s.

Eval mutations (temporary code changes, reverted):

| Check | Change | Failing tests |
|---|---|---|
| C3 | all mutual inductances 0 | c1, c2, c5_c12, c8, decade |
| C11 | no mutual inductance between layers | c5_c12, c8, decade |
| C13 | imaginary part of the segment currents dropped | c5_c12 |
| C16 | wall clock in the output | c9_c15 |

## Test changes

TC-049-1, TC-049-2: the layout tool list gets `hf` (tests `unknown_tool_is_an_error`, `kelvin_through_the_cli`).

## Open problems
