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

Linux, 8 cores, 2026-12-26, other agents running (1-minute load 2.9 to 9.3 at the start of
each repeat, listed per circuit). Every circuit was run 5 times with
`target/release/examples/exact_steps <circuit> 15`; a time below is the median of the 5
medians of 15 runs, with the range of the 5. The absolute times move by up to a factor of 2
with the load of the machine; the ratios of one run move much less (lc7: linexact against the
engine -52 % to -66 % in all runs).

### At equal error

Target: the largest error of the engine at `reltol = 1e-4` (default) and `1e-6`. For each
method the fastest setting whose error is at most the target.

| Circuit | Target | Engine ms | Exact prototype ms | Change | linexact ms | Change |
|---|---|---|---|---|---|---|
| rc_ladder_100 | 4.17e-04 V (reltol 1e-4) | 8.211 | 20.064 (h=tstep, m=4) | +144 % | 50.246 | +512 % |
| rc_ladder_100 | 6.45e-05 V (reltol 1e-6) | 17.180 | 20.064 (h=tstep, m=4) | +17 % | 50.246 | +192 % |
| lc7 | 4.54e-04 V (reltol 1e-4) | 1.129 | 0.207 (h=tstep, m=2) | -82 % | 0.433 | -62 % |
| lc7 | 4.01e-05 V (reltol 1e-6) | 2.460 | 0.211 (h=tstep, m=4) | -91 % | 0.433 | -82 % |
| dense30 | 1.53e-04 V (reltol 1e-4) | 9.668 | 1.759 (h=tstep, m=2) | -82 % | 3.534 | -63 % |
| dense30 | 1.04e-05 V (reltol 1e-6) | 15.000 | 1.877 (h=tstep, m=4) | -87 % | 3.534 | -76 % |
| buck | 2.54e-02 V (reltol 1e-4) | 3.262 | not reached | - | 5.268 | +61 % |
| buck | 3.81e-02 V (reltol 1e-6) | 3.262 | not reached | - | 5.268 | +61 % |
| mixed30 | 9.46e-03 V (reltol 1e-4) | 113.736 | not reached | - | 116.197 | +2 % |
| mixed30 | 4.80e-04 V (reltol 1e-6) | 324.347 | not reached | - | not reached | - |

- R2: lc7 and dense30 are faster by more than 30 % at both targets, with the prototype and
  with `linexact`. rc_ladder_100 is slower. buck and mixed30: the prototype does not reach
  the target; `linexact` falls back to the normal solver there (the differences in that column
  are noise of the machine: it is the same computation as the engine row).
- C5 (lc7 with `linexact=1`): 0.433 ms, range 0.406 to 0.715 ms.

### All rows

#### rc_ladder_100  (load: 4.27, 3.84, 3.56, 3.18, 2.91)

| method | setting | points | max error (V) | median ms | min..max of the 5 medians |
|---|---|---|---|---|---|
| engine | reltol=1e-3 | 1320 | 1.42e-3 | 5.879 | 4.813..6.406 |
| engine | reltol=1e-4 | 1674 | 4.17e-4 | 8.211 | 6.712..15.369 |
| engine | reltol=1e-5 | 2279 | 1.03e-4 | 12.295 | 10.406..13.888 |
| engine | reltol=1e-6 | 3331 | 6.45e-5 | 17.180 | 16.657..21.285 |
| engine | reltol=1e-7 | 5223 | 6.32e-5 | 27.775 | 26.925..32.761 |
| linexact | backend=linexact | 1001 | 5.38e-8 | 50.246 | 44.091..90.444 |
| exact | h=tstep, m=0 | 1001 | 2.79e-2 | 17.671 | 14.783..27.556 |
| exact | h=tstep, m=2 | 1001 | 1.44e-3 | 18.669 | 15.600..28.370 |
| exact | h=tstep, m=4 | 1001 | 4.47e-5 | 20.064 | 16.941..30.422 |
| exact | h=tstep, m=6 | 1001 | 2.80e-6 | 21.152 | 17.857..33.651 |
| exact | h=tstep, m=8 | 1001 | 1.85e-7 | 22.264 | 18.350..35.872 |
| exact | h=tstep, m=10 | 1001 | 5.38e-8 | 22.713 | 19.637..37.158 |
| exact | h=tstep, m=12 | 1001 | 5.38e-8 | 22.730 | 21.089..41.386 |
| exact | h=tstep, m=14 | 1001 | 5.35e-8 | 26.824 | 24.469..46.804 |
| exact | h=tstep, m=16 | 1001 | 5.45e-8 | 33.302 | 28.154..60.623 |
| exact | h=tstep, m=20 | 1001 | 6.84e-8 | 43.232 | 36.175..66.278 |

| target (engine error) | engine ms | exact ms (setting) | change | linexact ms | change |
|---|---|---|---|---|---|
| reltol=1e-4: 4.17e-04 V | 8.211 | 20.064 (h=tstep, m=4) | +144 % | 50.246 | +512 % |
| reltol=1e-6: 6.45e-05 V | 17.180 | 20.064 (h=tstep, m=4) | +17 % | 50.246 | +192 % |

#### lc7  (load: 4.22, 4.22, 4.22, 4.22, 4.22)

| method | setting | points | max error (V) | median ms | min..max of the 5 medians |
|---|---|---|---|---|---|
| engine | reltol=1e-3 | 1298 | 8.94e-4 | 0.822 | 0.741..0.916 |
| engine | reltol=1e-4 | 1828 | 4.54e-4 | 1.129 | 0.944..1.759 |
| engine | reltol=1e-5 | 2831 | 1.74e-4 | 1.622 | 1.393..2.279 |
| engine | reltol=1e-6 | 4453 | 4.01e-5 | 2.460 | 2.183..2.745 |
| engine | reltol=1e-7 | 6608 | 1.03e-5 | 3.625 | 3.334..3.871 |
| linexact | backend=linexact | 1001 | 8.14e-11 | 0.433 | 0.406..0.715 |
| exact | h=tstep, m=0 | 1001 | 2.34e-3 | 0.205 | 0.183..0.394 |
| exact | h=tstep, m=2 | 1001 | 1.46e-4 | 0.207 | 0.184..0.249 |
| exact | h=tstep, m=4 | 1001 | 9.11e-6 | 0.211 | 0.187..0.371 |
| exact | h=tstep, m=6 | 1001 | 5.69e-7 | 0.213 | 0.189..0.433 |
| exact | h=tstep, m=8 | 1001 | 3.56e-8 | 0.212 | 0.199..0.461 |
| exact | h=tstep, m=10 | 1001 | 2.27e-9 | 0.216 | 0.201..0.380 |
| exact | h=tstep, m=12 | 1001 | 1.75e-10 | 0.219 | 0.205..0.436 |
| exact | h=tstep, m=14 | 1001 | 4.13e-11 | 0.221 | 0.206..0.347 |
| exact | h=tstep, m=16 | 1001 | 8.63e-12 | 0.224 | 0.208..0.384 |
| exact | h=tstep, m=20 | 1001 | 8.60e-10 | 0.231 | 0.215..0.353 |

| target (engine error) | engine ms | exact ms (setting) | change | linexact ms | change |
|---|---|---|---|---|---|
| reltol=1e-4: 4.54e-04 V | 1.129 | 0.207 (h=tstep, m=2) | -82 % | 0.433 | -62 % |
| reltol=1e-6: 4.01e-05 V | 2.460 | 0.211 (h=tstep, m=4) | -91 % | 0.433 | -82 % |

#### dense30  (load: 4.22, 4.22, 4.12, 4.12, 4.27)

| method | setting | points | max error (V) | median ms | min..max of the 5 medians |
|---|---|---|---|---|---|
| engine | reltol=1e-3 | 1019 | 1.36e-4 | 9.668 | 8.085..20.768 |
| engine | reltol=1e-4 | 1035 | 1.53e-4 | 9.965 | 8.671..19.204 |
| engine | reltol=1e-5 | 1078 | 4.37e-5 | 11.685 | 9.678..23.078 |
| engine | reltol=1e-6 | 1213 | 1.04e-5 | 15.000 | 12.750..15.531 |
| engine | reltol=1e-7 | 1487 | 2.56e-6 | 21.152 | 19.623..23.128 |
| linexact | backend=linexact | 1001 | 5.02e-10 | 3.534 | 2.683..4.422 |
| exact | h=tstep, m=0 | 1001 | 1.89e-4 | 1.690 | 1.326..1.756 |
| exact | h=tstep, m=2 | 1001 | 1.18e-5 | 1.759 | 1.357..1.817 |
| exact | h=tstep, m=4 | 1001 | 7.38e-7 | 1.877 | 1.394..1.952 |
| exact | h=tstep, m=6 | 1001 | 4.61e-8 | 1.925 | 1.444..2.018 |
| exact | h=tstep, m=8 | 1001 | 2.88e-9 | 1.996 | 1.538..2.093 |
| exact | h=tstep, m=10 | 1001 | 2.41e-10 | 2.067 | 1.588..2.165 |
| exact | h=tstep, m=12 | 1001 | 5.45e-11 | 2.055 | 1.582..2.318 |
| exact | h=tstep, m=14 | 1001 | 1.90e-9 | 2.092 | 1.628..2.395 |
| exact | h=tstep, m=16 | 1001 | 1.12e-8 | 2.157 | 1.674..2.463 |
| exact | h=tstep, m=20 | 1001 | 7.96e-8 | 2.274 | 1.716..2.609 |

| target (engine error) | engine ms | exact ms (setting) | change | linexact ms | change |
|---|---|---|---|---|---|
| reltol=1e-4: 1.53e-04 V | 9.668 | 1.759 (h=tstep, m=2) | -82 % | 3.534 | -63 % |
| reltol=1e-6: 1.04e-05 V | 15.000 | 1.877 (h=tstep, m=4) | -87 % | 3.534 | -76 % |

#### buck  (load: 4.08, 3.92, 4.78, 5.51, 5.31)

| method | setting | points | max error (V) | median ms | min..max of the 5 medians |
|---|---|---|---|---|---|
| engine | reltol=1e-3 | 2809 | 1.40e-1 | 4.462 | 2.206..4.987 |
| engine | reltol=1e-4 | 3108 | 2.54e-2 | 3.262 | 2.480..8.079 |
| engine | reltol=1e-5 | 3390 | 1.33e-2 | 5.736 | 2.660..6.636 |
| engine | reltol=1e-6 | 4176 | 3.81e-2 | 4.366 | 3.187..7.601 |
| engine | reltol=1e-7 | 7430 | 7.57e-3 | 9.504 | 5.390..11.503 |
| linexact | backend=machine code | 3108 | 2.54e-2 | 5.268 | 2.483..5.684 |
| exact | h=tstep/1 | 2001 | 3.21e0 | 6.179 | 4.669..10.602 |
| proto-trap | h=tstep/1 | 2001 | 3.21e0 | 11.351 | 5.226..12.181 |
| exact | h=tstep/2 | 4001 | 1.18e0 | 19.899 | 8.741..21.474 |
| proto-trap | h=tstep/2 | 4001 | 1.18e0 | 16.381 | 10.098..22.678 |
| exact | h=tstep/4 | 8001 | 1.92e0 | 34.023 | 18.262..40.781 |
| proto-trap | h=tstep/4 | 8001 | 1.92e0 | 40.706 | 19.038..43.569 |
| exact | h=tstep/8 | 16001 | 4.30e-1 | 69.959 | 31.797..73.874 |
| proto-trap | h=tstep/8 | 16001 | 4.30e-1 | 65.983 | 34.723..77.733 |
| exact | h=tstep/16 | 32001 | 2.06e-1 | 116.138 | 59.423..141.997 |
| proto-trap | h=tstep/16 | 32001 | 2.05e-1 | 123.641 | 66.173..135.295 |

| target (engine error) | engine ms | exact ms (setting) | change | linexact ms | change |
|---|---|---|---|---|---|
| reltol=1e-4: 2.54e-02 V | 3.262 | not reached | - | 5.268 | +61 % |
| reltol=1e-6: 3.81e-02 V | 3.262 | not reached | - | 5.268 | +61 % |

#### mixed30  (load: 5.04, 6.60, 8.41, 8.72, 9.34)

| method | setting | points | max error (V) | median ms | min..max of the 5 medians |
|---|---|---|---|---|---|
| engine | reltol=1e-3 | 6100 | 1.88e-2 | 68.566 | 32.746..73.073 |
| engine | reltol=1e-4 | 10654 | 9.46e-3 | 113.736 | 45.592..123.094 |
| engine | reltol=1e-5 | 19336 | 1.94e-3 | 180.647 | 75.330..226.262 |
| engine | reltol=1e-6 | 37290 | 4.80e-4 | 324.347 | 220.746..412.784 |
| engine | reltol=1e-7 | 71916 | 1.22e-4 | 603.995 | 224.342..676.825 |
| linexact | backend=machine code | 10654 | 9.46e-3 | 116.197 | 40.864..131.728 |
| exact | h=tstep/1 | 1001 | 5.09e1 | 111.794 | 49.924..203.740 |
| proto-trap | h=tstep/1 | 1001 | 5.09e1 | 174.873 | 102.400..235.962 |
| exact | h=tstep/2 | 2001 | 1.46e1 | 146.852 | 63.331..156.959 |
| proto-trap | h=tstep/2 | 2001 | 1.46e1 | 228.665 | 106.118..260.138 |
| exact | h=tstep/4 | 4001 | 7.62e0 | 262.230 | 120.288..292.556 |
| proto-trap | h=tstep/4 | 4001 | 7.62e0 | 409.525 | 234.160..478.391 |
| exact | h=tstep/8 | 8001 | 3.51e0 | 433.511 | 267.407..503.828 |
| proto-trap | h=tstep/8 | 8001 | 3.51e0 | 629.620 | 577.871..1253.744 |
| exact | h=tstep/16 | 16001 | 1.35e0 | 499.519 | 472.288..1294.300 |
| proto-trap | h=tstep/16 | 16001 | 1.35e0 | 1035.908 | 733.928..1528.581 |

| target (engine error) | engine ms | exact ms (setting) | change | linexact ms | change |
|---|---|---|---|---|---|
| reltol=1e-4: 9.46e-03 V | 113.736 | not reached | - | 116.197 | +2 % |
| reltol=1e-6: 4.80e-04 V | 324.347 | not reached | - | not reached | - |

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
