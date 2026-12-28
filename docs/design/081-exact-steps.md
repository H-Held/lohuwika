# 081 - Exact time steps for linear circuits: measurement and design

Ticket: LoHuWiKa#081 (ENG-20). Status: phase 2 built, `.options linexact=1`, only for
circuits that are linear as a whole.

## Result

- **Decision (R2): build.** At equal largest error the exact steps are at least 30 % faster on
  2 of the 5 circuits: lc7 and dense30 (table "At equal error"). The rule needs 2.
- **What was built:** `.options linexact=1` steps a circuit that is linear as a whole with the
  exact map `exp(A h)` per step. Not built: the split of a linear part from nonlinear parts at
  ports (reason in "Port coupling").
- **Who gains:** small and dense linear networks with fast modes and smooth sources: filters,
  reduced board models. A sparse ladder of 100 sections is slower (the map is dense).

## Commands

```sh
cargo build --release --locked -p lohuwika-core --example exact_steps
target/release/examples/exact_steps lc7 15    # one circuit, median of 15 runs (C2, C5)
target/release/examples/exact_steps all 15    # all 5 circuits
```

Source and method: `crates/lohuwika-core/examples/exact_steps.rs` (doc comment at the top).
Every time is the median of the runs after one warm-up run, one thread, release build.
`scripts/benchmark.sh` (named in eval.md) compares the C++ reference with the Rust port and
needs the C++ binaries; it does not cover this comparison, so the example program is used.

## Measurement

Linux, 8 cores, 2026-12-26 02:31 to 02:39 UTC, commit of the merge with `dev` before the
ticket merge, other agents running (1-minute load 2.6 to 6.7 at the start of each repeat,
listed per circuit). Every circuit was run 5 times with
`target/release/examples/exact_steps <circuit> 15`; a time below is the median of the 5
medians of 15 runs, with the range of the 5. Absolute times move by up to a factor of 2 with
the load of the machine; the ratios of one run move much less (lc7: linexact against the
engine -52 % to -66 % in all runs of the day).

### At equal error

Target: the largest error of the engine at `reltol = 1e-4` (default) and `1e-6`. For each
method the fastest setting whose error is at most the target.

| Circuit | Target | Engine ms | Exact prototype ms | Change | linexact ms | Change |
|---|---|---|---|---|---|---|
| rc_ladder_100 | 4.17e-04 V (reltol 1e-4) | 9.847 | 22.279 (h=tstep, m=4) | +126 % | 53.652 | +445 % |
| rc_ladder_100 | 6.45e-05 V (reltol 1e-6) | 23.847 | 22.279 (h=tstep, m=4) | -7 % | 53.652 | +125 % |
| lc7 | 4.54e-04 V (reltol 1e-4) | 1.481 | 0.248 (h=tstep, m=2) | -83 % | 0.585 | -60 % |
| lc7 | 4.01e-05 V (reltol 1e-6) | 3.184 | 0.252 (h=tstep, m=4) | -92 % | 0.585 | -82 % |
| dense30 | 1.53e-04 V (reltol 1e-4) | 12.206 | 1.888 (h=tstep, m=2) | -85 % | 3.879 | -68 % |
| dense30 | 1.04e-05 V (reltol 1e-6) | 18.526 | 1.951 (h=tstep, m=4) | -89 % | 3.879 | -79 % |
| buck | 2.54e-02 V (reltol 1e-4) | 3.286 | not reached | - | 3.271 | -0 % |
| buck | 3.81e-02 V (reltol 1e-6) | 3.286 | not reached | - | 3.271 | -0 % |
| mixed30 | 9.46e-03 V (reltol 1e-4) | 71.754 | not reached | - | 60.102 | -16 % |
| mixed30 | 4.80e-04 V (reltol 1e-6) | 162.423 | not reached | - | not reached | - |

- **R2 (C3):** lc7 and dense30 are faster by more than 30 % at both targets, with the
  prototype (-83 %, -85 %) and with `linexact` (-60 %, -68 %). rc_ladder_100 is slower.
  buck and mixed30: the prototype does not reach the target; `linexact` falls back to the
  normal solver there, so that column is the same computation as the engine row (its
  difference is noise of the machine).
- **C2:** `exact_steps lc7 15` run again 5 times right after (load 8.0 to 8.3): medians
  engine 1.521 ms (+2.7 %), linexact 0.583 ms (-0.3 %). Within 10 %.
- **C5** (lc7 with `linexact=1`): 0.585 ms in the report, 0.583 ms in the rerun.

### All rows

#### rc_ladder_100  (load: 3.10, 3.91, 4.19, 4.47, 4.57)

| method | setting | points | max error (V) | median ms | min..max of the 5 medians |
|---|---|---|---|---|---|
| engine | reltol=1e-3 | 1320 | 1.42e-3 | 6.800 | 6.654..10.601 |
| engine | reltol=1e-4 | 1674 | 4.17e-4 | 9.847 | 9.208..14.225 |
| engine | reltol=1e-5 | 2279 | 1.03e-4 | 14.830 | 14.262..15.999 |
| engine | reltol=1e-6 | 3331 | 6.45e-5 | 23.847 | 21.061..36.034 |
| engine | reltol=1e-7 | 5223 | 6.32e-5 | 37.531 | 36.326..37.763 |
| linexact | backend=linexact | 1001 | 5.38e-8 | 53.652 | 50.933..79.333 |
| exact | h=tstep, m=0 | 1001 | 2.79e-2 | 20.031 | 17.602..24.619 |
| exact | h=tstep, m=2 | 1001 | 1.44e-3 | 20.314 | 20.219..26.542 |
| exact | h=tstep, m=4 | 1001 | 4.47e-5 | 22.279 | 21.481..29.495 |
| exact | h=tstep, m=6 | 1001 | 2.80e-6 | 23.131 | 22.693..32.721 |
| exact | h=tstep, m=8 | 1001 | 1.85e-7 | 24.555 | 23.794..24.958 |
| exact | h=tstep, m=10 | 1001 | 5.38e-8 | 26.141 | 24.532..26.389 |
| exact | h=tstep, m=12 | 1001 | 5.38e-8 | 28.434 | 27.207..38.412 |
| exact | h=tstep, m=14 | 1001 | 5.35e-8 | 32.594 | 31.676..43.172 |
| exact | h=tstep, m=16 | 1001 | 5.45e-8 | 37.724 | 36.373..39.156 |
| exact | h=tstep, m=20 | 1001 | 6.84e-8 | 50.298 | 47.822..52.162 |

| target (engine error) | engine ms | exact ms (setting) | change | linexact ms | change |
|---|---|---|---|---|---|
| reltol=1e-4: 4.17e-04 V | 9.847 | 22.279 (h=tstep, m=4) | +126 % | 53.652 | +445 % |
| reltol=1e-6: 6.45e-05 V | 23.847 | 22.279 (h=tstep, m=4) | -7 % | 53.652 | +125 % |

#### lc7  (load: 2.64, 2.64, 2.75, 2.75, 2.75)

| method | setting | points | max error (V) | median ms | min..max of the 5 medians |
|---|---|---|---|---|---|
| engine | reltol=1e-3 | 1298 | 8.94e-4 | 1.108 | 0.902..1.663 |
| engine | reltol=1e-4 | 1828 | 4.54e-4 | 1.481 | 1.240..2.498 |
| engine | reltol=1e-5 | 2831 | 1.74e-4 | 2.140 | 1.784..2.282 |
| engine | reltol=1e-6 | 4453 | 4.01e-5 | 3.184 | 2.953..5.409 |
| engine | reltol=1e-7 | 6608 | 1.03e-5 | 5.077 | 4.215..5.102 |
| linexact | backend=linexact | 1001 | 8.14e-11 | 0.585 | 0.487..1.083 |
| exact | h=tstep, m=0 | 1001 | 2.34e-3 | 0.246 | 0.199..0.487 |
| exact | h=tstep, m=2 | 1001 | 1.46e-4 | 0.248 | 0.202..0.493 |
| exact | h=tstep, m=4 | 1001 | 9.11e-6 | 0.252 | 0.206..0.496 |
| exact | h=tstep, m=6 | 1001 | 5.69e-7 | 0.257 | 0.208..0.504 |
| exact | h=tstep, m=8 | 1001 | 3.56e-8 | 0.259 | 0.211..0.511 |
| exact | h=tstep, m=10 | 1001 | 2.27e-9 | 0.264 | 0.215..0.436 |
| exact | h=tstep, m=12 | 1001 | 1.75e-10 | 0.267 | 0.217..0.269 |
| exact | h=tstep, m=14 | 1001 | 4.13e-11 | 0.272 | 0.221..0.274 |
| exact | h=tstep, m=16 | 1001 | 8.63e-12 | 0.277 | 0.224..0.285 |
| exact | h=tstep, m=20 | 1001 | 8.60e-10 | 0.282 | 0.230..0.573 |

| target (engine error) | engine ms | exact ms (setting) | change | linexact ms | change |
|---|---|---|---|---|---|
| reltol=1e-4: 4.54e-04 V | 1.481 | 0.248 (h=tstep, m=2) | -83 % | 0.585 | -60 % |
| reltol=1e-6: 4.01e-05 V | 3.184 | 0.252 (h=tstep, m=4) | -92 % | 0.585 | -82 % |

#### dense30  (load: 2.75, 2.75, 2.93, 2.93, 3.10)

| method | setting | points | max error (V) | median ms | min..max of the 5 medians |
|---|---|---|---|---|---|
| engine | reltol=1e-3 | 1019 | 1.36e-4 | 12.206 | 11.942..18.062 |
| engine | reltol=1e-4 | 1035 | 1.53e-4 | 12.420 | 12.180..12.965 |
| engine | reltol=1e-5 | 1078 | 4.37e-5 | 14.558 | 12.851..22.358 |
| engine | reltol=1e-6 | 1213 | 1.04e-5 | 18.526 | 16.705..29.908 |
| engine | reltol=1e-7 | 1487 | 2.56e-6 | 26.945 | 26.021..28.434 |
| linexact | backend=linexact | 1001 | 5.02e-10 | 3.879 | 3.745..4.173 |
| exact | h=tstep, m=0 | 1001 | 1.89e-4 | 1.815 | 1.721..1.818 |
| exact | h=tstep, m=2 | 1001 | 1.18e-5 | 1.888 | 1.789..1.895 |
| exact | h=tstep, m=4 | 1001 | 7.38e-7 | 1.951 | 1.860..1.969 |
| exact | h=tstep, m=6 | 1001 | 4.61e-8 | 2.020 | 1.923..2.067 |
| exact | h=tstep, m=8 | 1001 | 2.88e-9 | 2.099 | 1.976..2.118 |
| exact | h=tstep, m=10 | 1001 | 2.41e-10 | 2.148 | 2.042..3.525 |
| exact | h=tstep, m=12 | 1001 | 5.45e-11 | 2.205 | 2.112..2.233 |
| exact | h=tstep, m=14 | 1001 | 1.90e-9 | 2.297 | 2.197..3.582 |
| exact | h=tstep, m=16 | 1001 | 1.12e-8 | 2.371 | 2.274..3.918 |
| exact | h=tstep, m=20 | 1001 | 7.96e-8 | 2.554 | 2.475..2.612 |

| target (engine error) | engine ms | exact ms (setting) | change | linexact ms | change |
|---|---|---|---|---|---|
| reltol=1e-4: 1.53e-04 V | 12.206 | 1.888 (h=tstep, m=2) | -85 % | 3.879 | -68 % |
| reltol=1e-6: 1.04e-05 V | 18.526 | 1.951 (h=tstep, m=4) | -89 % | 3.879 | -79 % |

#### buck  (load: 4.50, 4.41, 4.46, 4.42, 4.44)

| method | setting | points | max error (V) | median ms | min..max of the 5 medians |
|---|---|---|---|---|---|
| engine | reltol=1e-3 | 2809 | 1.40e-1 | 2.946 | 2.686..4.747 |
| engine | reltol=1e-4 | 3108 | 2.54e-2 | 3.286 | 2.911..5.388 |
| engine | reltol=1e-5 | 3390 | 1.33e-2 | 3.593 | 3.230..5.723 |
| engine | reltol=1e-6 | 4176 | 3.81e-2 | 4.256 | 3.886..4.429 |
| engine | reltol=1e-7 | 7430 | 7.57e-3 | 7.133 | 6.385..8.124 |
| linexact | backend=machine code | 3108 | 2.54e-2 | 3.271 | 2.923..3.372 |
| exact | h=tstep/1 | 2001 | 3.21e0 | 6.011 | 5.448..16.892 |
| proto-trap | h=tstep/1 | 2001 | 3.21e0 | 11.151 | 6.088..18.178 |
| exact | h=tstep/2 | 4001 | 1.18e0 | 11.661 | 11.181..20.335 |
| proto-trap | h=tstep/2 | 4001 | 1.18e0 | 12.775 | 12.369..22.807 |
| exact | h=tstep/4 | 8001 | 1.92e0 | 23.270 | 22.247..29.401 |
| proto-trap | h=tstep/4 | 8001 | 1.92e0 | 24.259 | 24.026..25.715 |
| exact | h=tstep/8 | 16001 | 4.30e-1 | 45.383 | 41.431..72.065 |
| proto-trap | h=tstep/8 | 16001 | 4.30e-1 | 45.090 | 44.297..77.505 |
| exact | h=tstep/16 | 32001 | 2.06e-1 | 78.654 | 77.139..80.975 |
| proto-trap | h=tstep/16 | 32001 | 2.05e-1 | 78.654 | 77.103..91.987 |

| target (engine error) | engine ms | exact ms (setting) | change | linexact ms | change |
|---|---|---|---|---|---|
| reltol=1e-4: 2.54e-02 V | 3.286 | not reached | - | 3.271 | -0 % |
| reltol=1e-6: 3.81e-02 V | 3.286 | not reached | - | 3.271 | -0 % |

#### mixed30  (load: 4.56, 4.65, 3.69, 6.74, 5.27)

| method | setting | points | max error (V) | median ms | min..max of the 5 medians |
|---|---|---|---|---|---|
| engine | reltol=1e-3 | 6114 | 2.23e-2 | 43.979 | 30.735..61.113 |
| engine | reltol=1e-4 | 10654 | 9.46e-3 | 71.754 | 53.297..127.677 |
| engine | reltol=1e-5 | 19336 | 1.94e-3 | 118.295 | 89.810..154.646 |
| engine | reltol=1e-6 | 37290 | 4.80e-4 | 162.423 | 125.312..333.417 |
| engine | reltol=1e-7 | 71916 | 1.22e-4 | 407.520 | 285.302..609.029 |
| linexact | backend=machine code | 10654 | 9.46e-3 | 60.102 | 42.816..116.865 |
| exact | h=tstep/1 | 1001 | 5.09e1 | 48.524 | 33.870..101.463 |
| proto-trap | h=tstep/1 | 1001 | 5.09e1 | 76.342 | 52.520..153.014 |
| exact | h=tstep/2 | 2001 | 1.46e1 | 61.212 | 45.183..132.634 |
| proto-trap | h=tstep/2 | 2001 | 1.46e1 | 82.237 | 68.181..197.813 |
| exact | h=tstep/4 | 4001 | 7.62e0 | 95.089 | 79.642..232.925 |
| proto-trap | h=tstep/4 | 4001 | 7.62e0 | 189.534 | 119.994..356.187 |
| exact | h=tstep/8 | 8001 | 3.51e0 | 218.283 | 133.759..404.984 |
| proto-trap | h=tstep/8 | 8001 | 3.51e0 | 342.150 | 198.778..572.845 |
| exact | h=tstep/16 | 16001 | 1.35e0 | 401.050 | 230.604..702.361 |
| proto-trap | h=tstep/16 | 16001 | 1.35e0 | 563.778 | 344.111..985.845 |

| target (engine error) | engine ms | exact ms (setting) | change | linexact ms | change |
|---|---|---|---|---|---|
| reltol=1e-4: 9.46e-03 V | 71.754 | not reached | - | 60.102 | -16 % |
| reltol=1e-6: 4.80e-04 V | 162.423 | not reached | - | not reached | - |

## Circuits

| Circuit | Content | Unknowns (linear) | Stop, tstep |
|---|---|---|---|
| rc_ladder_100 | 100 x (10 ohm, 1 nF) from a 1 V pulse (rise 2 us) | 102 (102) | 1 ms, 1 us |
| lc7 | Butterworth low-pass, 7th order, 1 MHz, 50 ohm, 1 V pulse (rise 100 ns) | 9 (9) | 20 us, 20 ns |
| dense30 | 30 nodes, R and C between every pair, 10 k and 5 pF to ground, 50 ohm source | 32 (32) | 100 ns, 0.1 ns |
| buck | 12 V pulse 100 kHz through a diode, freewheel diode, 10 uH, 10 uF, 2 ohm | 5 (2) | 400 us, 0.2 us |
| mixed30 | Cockcroft-Walton multiplier, 10 stages (20 diodes), then RC ladder of 9 sections | 31 (9) | 500 us, 0.5 us |

dense30 stands for the "080-style reduced model": LoHuWiKa#080 (reduced models) is not on
`dev`. A reduced model is a small dense RC network, the same shape.

## Methods

- **engine:** `Circuit::run` with the settings of `lohuwika run` (adaptive trapezoid,
  predictor error estimate, compiled solver, `max_step = min(tstep, tstop / 50)`), `reltol`
  from 1e-3 to 1e-7.
- **exact (phase 1 prototype):** `ExactStepper` (Padé (1, 1) with `m` squarings), one step of
  `tstep` per output point, `m` swept. For buck and mixed30: the linear part stepped by
  `ExactStepper` with the port potentials as inputs, Newton on the rest, step `tstep / 2^j`.
- **proto-trap:** the same Newton code on the whole circuit with trapezoid steps (buck,
  mixed30), to separate the effect of the exact map from the effect of the code.
- **linexact (phase 2):** the engine with `.options linexact=1`.
- **Error:** largest difference of any node potential at any output time against a reference.
  Linear circuits: extrapolated pairs of `ExactStepper` maps with sub-steps near `1e-3` over
  the fastest rate. Diode circuits: the engine at `reltol = 1e-9`, `abstol = 1e-12`,
  `max_step = tstep / 8`; the spread against `reltol = 1e-8` is listed.

## Port coupling (not built)

R3 asks to split linear subcircuits that touch nonlinear parts only through ports. The
prototype did this for buck and mixed30 and measured it:

- The error of the coupled exact steps equals the error of plain trapezoid steps at every step
  size (buck: 3.21 V at `tstep`, 0.206 V at `tstep / 16`; mixed30: 50.9 V and 1.35 V). The
  error comes from the nonlinear part and its port, not from the linear part.
- Neither reaches the error of the engine default with fixed steps; the engine needs its
  adaptive steps at the switching edges, and the exact map gives no larger step there.

So the port coupling gives no gain on these circuits and would change the transient solver,
which other tickets change at the same time. Decision (2026-12-26, Dennis's AI): a circuit
with any nonlinear part is not eligible; it runs on the normal solver with the notice.

## Design of `linexact`

Module `crates/lohuwika-core/src/sim/circuit/linexact.rs`, called from `table::solve` when
`Settings::linexact` is set.

1. **Eligibility.** Only R, C, L (also coupled), independent V and I sources with
   piecewise-linear waveforms (DC, pulse, PWL, trace; jumps allowed), ammeters and probes.
   Anything else gives `linexact: circuit not eligible: <reason>` as the first warning line
   and the normal solver, so the result is the default result bit for bit. Reasons: a
   nonlinear part (named by its kind), sine and interference sources, pin or load drivers,
   monitors, junction charges, initial voltages with an operating point, more than 400
   unknowns, a singular matrix (capacitor loop with a voltage source, inductor cut set with a
   current source), a singular DC matrix (node without DC path to ground, e.g. a floating
   capacitor loop).
2. **State.** MNA `C x' + G x = B u`, `C` singular. The state is `q = (C x)_S` (charges and
   fluxes of a maximal set `S` of independent rows of `C`, found by a rank-revealing
   elimination). With the left null space `N` of `C`, `K = [C_S; N^T G]` is regular for an
   eligible circuit and gives `x = X_q q + X_u u`. Then `q' = A q + B_q u` with
   `A = -G_S X_q`, `B_q = B_S - G_S X_u`. The algebraic unknowns follow `u` at once, also at a
   jump.
3. **Step.** Inputs linear over the step: `exp([[A h, B_q h, 0], [0, 0, I], [0, 0, 0]])` gives
   `Phi`, `G1`, `G2` and `q1 = Phi q0 + G1 u0 + G2 (u1 - u0)` exactly (Higham 2005, Padé
   (13, 13) with scaling and squaring, `crates/lohuwika-math/src/expm.rs`).
4. **Steps.** `max_step` each; a corner of a source or a breakpoint ends a step. The maps are
   cached per step size (key `h / max_step` to 1e-12); at 64 sizes the cache is cleared and
   refilled (no error).
5. **Start.** Operating point `G x = B u(0)`, or the initial voltages without one (first row
   holds the start values, as on the normal solvers).

## Limits

- Dense: memory `(r + 2p)^2`, time per step `r^2 + n r`. Slower than the sparse engine on a
  long sparse ladder (rc_ladder_100).
- Conditioning: a voltage that is a small difference of large fluxes (coupled inductors with a
  large load resistor) loses digits like `R / (omega L)`; the error grows with that ratio.
- No step control: the step is `max_step`. The result is exact at the step ends for the
  piecewise-linear input; between them the output has no points.

## Tests

- `crates/lohuwika-core/tests/linexact.rs`: closed solutions (RC pulse, series RLC, coupled
  inductors, current source, initial voltage, jumps), cache refill over 64 sizes, and the
  notice plus the default result for a diode, a capacitor loop with a source, a floating
  capacitor loop and a sine source.
- `crates/lohuwika-core/tests/golden.rs`, `golden_cases_with_linexact` (C7): every golden
  case with `linexact = true`. Not eligible: notice and the golden result. Eligible (17
  cases): within `reltol |x| + abstol` plus the error bound of the golden run (trapezoid,
  BDF2 or backward Euler, docs/TESTING.md "Exact solutions", derivatives from a run with a 16
  times smaller step). C8: with `exp(W)` replaced by `I + W` the test fails in 4 cases
  (sim_rc_adaptive, solver_rl_probe, solver_initial_voltage, trace_driver).
- `crates/lohuwika-spice/tests/spice_import.rs`, `crates/lohuwika-cli/tests/linexact.rs`:
  option values, the error `.options linexact: expected 0 or 1`, the notice on standard error.
