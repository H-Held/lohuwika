# 330 - Summary

- Result: `runaway.cir` gives `bak1` 3.66912 V, `bakm` 4.8 V (ngspice 3.669 V, 4.799 V), in both solvers, without
  `--max-step`. Without `R14`: 3.66711 V, 4.8 V. Before: 2.0e10 V with exit code 0, without `R14` a singular matrix.
- Cause: with `uic` the inner node of the diode (behind `rs`) starts at 0 V and reaches `v(sc)` in the first step.
  The extrapolated Newton start of the second step was 9.27 V there, 4.47 V forward on the junction, exponent 165.
  Linearised there the diode has 1e39 S. The other conductances of its nodes are lost in rounding, the common voltage
  of both nodes is free, Newton moved it to -2.5e8 V. The relative convergence test (`reltol * |x|`) accepted it.
- Fix: `past_diode_law` (`transient.rs`): a diode junction above exponent 100 (`EXP_TOP` in `device.rs`, where
  `limited_exp` turns into a straight line). An extrapolated start past it is dropped in both solvers
  (`step_with`, compiled `Sim::step`/`Sim::start`): the step starts from the last point with backward Euler, as
  after an event.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `d531633e`, `tickets/330-step-control-runs-away/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-25 | Limit at exponent 100, the end of the diode law | a start there means `is * e^100` A; no real circuit has it, so normal runs keep their bits. The Newton damping rule (0.3 V) would change the starts of every rectifier |
| 2026-12-25 | Only diodes (`Kind::D`) | the ticket has a diode; BJT junctions have the same law, not changed (scope) |
| 2026-12-26 | Restart with backward Euler, not the last point with the trapezoid rule | the trapezoid variant made `regress_281.rs` ring (peak `v(p)` 341.03 V, limit 323.2 V ± 1 %). The old program failed Newton at these starts down to the smallest step and then went on with backward Euler (`forget`); the restart goes there at once |
| 2026-12-25 | R2 met through the cause, no new residual check | the residual of the wrong step is within the rounding of the 1e39 S entries; a check would need a new limit |
| 2026-12-25 | C4: B load `I=sqrt(v(bak) - 5)` | no real value at 4.8 V: exit 1, `MNA has NaN or infinite coefficients (t=0 s, ...)`, no CSV |
| 2026-12-25 | C6 deviation: `Cb`, `Bl` between two new nets `fl`, `fm` | `Cb`, `Bl` between `bak` and one new net still have a path (capacitors count as DC paths) and run with a valid result. Two nets off ground: exit 1, `nodes 'fl', 'fm' have no DC path to ground (floating)` |

## Rejected approaches

- Last point as start with the trapezoid rule: see decisions (281 rings).
- Count such a start as a failed Newton attempt: 330 wrong again (`bakm` 1.88e10 V); a shorter step extrapolates to
  just below exponent 100, still 1e36 S.
- Residual check after convergence: see decisions.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test regress_330` before the fix | 4 passed; 2 failed (`bakm` 1.99969e10 V; `MNA singular or ill-conditioned matrix (t=0 s, dt=9.54e-11 s)`) |
| the same after the fix | 6 passed; 0 failed |
| `cargo test --release -p lohuwika-core --lib past_the_diode` (positive and negative) | 1 passed; 0 failed |
| `cargo test --workspace --release --locked --no-fail-fast -j 4` on 6d32bbdd (dev merged; later dev changes only `tickets/`) | 3542 passed; 4 failed; 20 ignored. The 4: browser tests `lohuwika-layout/tests/field.rs` c1, c4, c5, c6, `no headless browser` (no Chromium here, CI runs them) |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | clean, `advisories ok, bans ok, licenses ok, sources ok` |

eval.md: C1 3.66912 V, 4.8 V. C2 the test fails on the commit before the fix. C3 highest `v(bak)` 4.8 V < 5.15 V. C4,
C6 negative tests pass. C5 4.8 V. C7 full run above. C8 `git diff --stat origin/dev -- engine-golden crates/*/tests/oracle`
empty. Edge cases: `rs=0 cjo=0` 3.68041 V, 4.8 V; `--fixed-step` 3.66912 V, 4.8 V (`runaway_edge_cases`).

## Test changes

None.

## Not verified, open points

- 4 browser tests not run here (no Chromium), CI runs them. They do not touch the engine.
- 325 (locked) changes `Engine::step` and the compiled solver too; this change is in `step_with` before the scheme and
  in `Sim::start`, not in their lines.
