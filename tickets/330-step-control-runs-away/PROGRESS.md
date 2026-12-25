# 330 - Progress

Updated: 2026-12-26 00:00 UTC

## State

Fix and tests done (commits 8298391e, e27bda8b), dev merged (6d32bbdd). Full test run running.

## Cause

- `uic` sets `v(sc)` = 4.7 V. The inner node of `D12` (behind `rs`) is not in `.ic` and starts at 0 V. In the
  first step it reaches about 4.64 V (`rs * cjo` = 12 ps).
- The second step starts Newton from the linear extrapolation of the last two points: 4.64 + (4.64 - 0) = 9.27 V
  at the inner node, 4.47 V forward on the junction. Exponent 4.47 / 27 mV = 165, past the end of the diode law
  (`limited_exp` goes on as a line above 100). Linearised there, the diode has 1e39 S.
- Beside 1e39 S the 25 S of `rs`, 3e6 S of `Cb` and the B load are lost in rounding. The sum of the equations of
  the inner node and `bak` is gone, so the common voltage of both is free. Damped Newton moved it by 4e7 V per
  iteration.
- The convergence test is relative (`reltol * |x|`): at -2.5e8 V an update of 0.25 V counts as converged. The
  step was accepted with `v(bak)` -2.5e8 V. KCL was violated by about 1e37 A.
- Without `R14`: the same start gives a singular matrix at t = 0, dt = 9.54e-11 s.
- Both solvers: compiled (2.0e10 V) and general (`.options method=gear`, 2.8e9 V).

## Fix

- New `past_diode_law` (`transient.rs`): `true` if node voltages put a diode junction above exponent 100
  (`EXP_TOP`, the end of the law in `device.rs`).
- General solver (`step_with`) and compiled solver (`Sim::step`, `Sim::start`): an extrapolated start past the
  diode law is dropped. The step starts from the last point with backward Euler, as after an event (restart).

## Results

| Run | `bak1` | `bakm` |
|---|---|---|
| `runaway.cir` (compiled) | 3.66912 V | 4.8 V |
| with `.options method=gear` (general) | 3.66912 V | 4.8 V |
| without `R14` | 3.66711 V | 4.8 V |
| `rs`, `cjo` = 0 | 3.68041 V | 4.8 V |
| `--fixed-step` | 3.66912 V | 4.8 V |
| ngspice-47 | 3.669 V | 4.799 V |

Highest `v(bak)` 4.8 V (C3). 15014 accepted steps instead of 2062724.

## Decisions and assumptions

- 2026-12-25: Limit at exponent 100, the end of the diode law. A start there means a current of `is * e^100`. No
  real circuit has it, so normal runs keep their bits. A tighter limit (damping rule of Newton, 0.3 V) would change
  starts of every rectifier: rejected for that reason.
- 2026-12-25: Only diodes (`Kind::D`). The ticket has a diode. BJT junctions have the same law; not changed (scope).
- 2026-12-25: R2 is met through the cause. A residual check after convergence was rejected: in this case the
  residual is within the rounding of the 1e39 S entries, so it can not be seen without a new limit.
- 2026-12-25: C6 deviation. `Cb` and `Bl` between `bak` and a new net `fl` still have a path: capacitors count as DC
  paths in the netlist check, and the run gives a valid result (exit 0). The test puts `Cb` and `Bl` between two
  nets `fl`, `fm` without ground: exit 1, `nodes 'fl', 'fm' have no DC path to ground (floating)`.
- 2026-12-25: C4 B load without solution: `I=sqrt(v(bak) - 5)` (no real value at 4.8 V): exit 1,
  `MNA has NaN or infinite coefficients (t=0 s, ...)`, no CSV written.

## Rejected approaches

- Last point as start, but the trapezoid rule (8298391e): `regress_281.rs`
  `the_loaded_rectifier_runs_with_series_resistance_and_fixed_steps` failed, peak `v(p)` 341.03 V instead of 323.2 V.
  The old program failed Newton at these starts down to the smallest step, then went on with backward Euler
  (`forget`). Trapezoid from the last point converged and rang.
- Count such a start as a failed Newton attempt (shorter step): 330 wrong again (`bakm` 1.88e10 V). A shorter step
  extrapolates to just below exponent 100, still 1e36 S.
- Residual check after convergence: see decisions.
- Damping of the extrapolated start like a Newton update: changes bits of normal circuits.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test regress_330` before the fix | 4 passed; 2 failed (`bakm` 1.99969e10 V; `MNA singular or ill-conditioned matrix (t=0 s, dt=9.54e-11 s)`) |
| the same after the fix | 6 passed; 0 failed |
| `cargo test --release -p lohuwika-core --lib past_the_diode` | 1 passed; 0 failed |
| after e27bda8b: `--test newton_last_attempt --test regress_223 --test regress_252 --test regress_281 --test regress_330` | 3, 5, 5, 7, 6 passed; 0 failed |
| first full run on 8298391e | invalid: binary rebuilt during the run; it showed the 281 failure |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check` | clean |

## Test changes

None.

## Open problems

None.
