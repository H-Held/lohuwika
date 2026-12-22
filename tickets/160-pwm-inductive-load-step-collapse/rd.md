# 160 - Transient: PWM into an inductive LED line stops with a step collapse

- Status: in-progress
- Difficulty: expert (step control and Newton in `transient.rs`, golden data must stay)
- Task: ENG-01
- Requested by: Lucas
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/160-pwm-inductive-load-step-collapse
- Merge into: dev
- Needs: none
- Related: 030, 063, 117, 118, 119, 137
- Decision: none
- Version impact: Z

## Goal

A MOSFET switches an LED strip at 78 kHz over a 10 m cable. `lohuwika run` stops
after 1 us to 46 us of 384 us; ngspice runs the same files. The steps shrink until
the step limit is reached. Such power stages must run with default settings.

Measured 2026-12-16 on `c11d052`, Linux container:

| Netlist in `repro/` | Mode | Result |
|---|---|---|
| `led_line_clamp.cir` | adaptive | `maximum step count 3840001 exceeded at t = 1.032934e-6 s` |
| `led_line_clamp.cir` | `--fixed-step` | `maximum step count 3840001 exceeded at t = 1.381333e-5 s` |
| `led_line_clamp.cir` with `.options reltol=1e-3 abstol=1e-6` | adaptive | runs, values match the reference |
| `led_line_no_clamp.cir` (has these options already) | adaptive | `maximum step count 3840001 exceeded at t = 4.585637e-5 s` |

Reference: ngspice 44.2, same netlists, maximum step 0.2 ns:

| Netlist | vdmax | ilk | idmax | idavg |
|---|---|---|---|---|
| `led_line_clamp.cir` | 25.005 V | 2.1824 A | 2.1454 A | 68.47 mA |
| `led_line_no_clamp.cir` | 175.25 V | 2.2551 A | - | - |

## Findings

- Trigger in a variant of `led_line_clamp.cir` with RC snubber and 100 kOhm: 10 nF
  (`Cst`) across the B source with the kink `max(0, v - 19)`. Without `Cst`, or with
  8 Ohm instead of the B source, the adaptive run ends.
- Not the cause: level-1 MOSFET (a switch `S` fails too), body diode, `tt` of the
  clamp diode.
- Same variant with `reltol=1e-4` fails, with `abstol=1e-6` and `1e-9`. `reltol=1e-3`
  runs with both. Defaults: `reltol` 1e-4, `abstol` 1e-8.
- `method=gear`, and leaving out the 100 kOhm, give `Newton iteration failed` at
  t = 1.02 us, dt 4 to 8 fs.
- `led_line_no_clamp.cir` runs with `method=euler`, not with `trap` or `gear`.
- Which check rejects the steps (Newton or error estimate) is not known yet.

More findings from the speed work (2026-12-17, netlists in `scripts/bench/suite50` on
`ticket/161-fast-output-and-solver-base--reference`):

- The same collapse appears with tight tolerances in other converters: `smps_l1` with `reltol=3e-6 abstol=1e-9` stops at
  t = 0.69 us after 17.6 million steps, `smps_l2` at 1.3 ns after 3 million. With default tolerances both run. Seen in the
  compiled solver too, whose device derivatives are exact. So inexact derivatives are not the only cause.
- `smps_s2` with `reltol=3e-3` ends with `Newton iteration failed`.
- Reported by the authors of the netlists, not checked again: Newton failures at `reltol=1e-6` with ESR plus ESL in series
  with a capacitor, a diode parallel to a switch, a body diode at the high side switch, a floating NMOS gate.
- 162 is merged: adaptive trapezoid runs use `compiled/run.rs`, `--fixed-step` and Gear use the general solver
  (`transient.rs`). Fix and check both (general adaptive: `Settings::compiled = false` in a Rust test).

## Requirements

- R1: `led_line_clamp.cir` runs to 384 us with default tolerances, adaptive and with
  `--fixed-step`.
- R2: `led_line_no_clamp.cir` runs to 384 us, adaptive.
- R3: `vdmax`, `ilk`, `idmax`, `idavg` within 2 % of the reference table.
- R4: Each run needs at most 1 000 000 steps (`--max-steps 1000000`).
- R5: The cause is named in `SUMMARY.md` with the measurement that shows it.
- R6: Golden data, default tolerances and the results of existing tests unchanged.

## Edge cases and errors

- A netlist that really needs more steps than allowed: still exit 1 with
  `maximum step count <n> exceeded at t = <time> s; raise it with --max-steps`.
- No silent acceptance of a step that misses the tolerance.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/transient.rs` and `compiled/run.rs`: step control, Newton.
- `crates/lohuwika-cli/tests/`: new tests with both netlists.
- `docs/api/transient.md`, `docs/TASKS.md`, `CHANGELOG.md`.

## Out of scope

- Looser default tolerances or a higher default step limit as the fix.
- Speed against ngspice.
- The rest of ENG-01 (`gmin`, names in singular-matrix errors).

## Decisions and assumptions

- 2026-12-16: 2 % limit as for switching times in `docs/TASKS.md` (assumed).
- 2026-12-16: limit of 1 000 000 steps, about 26 times the 38 400 steps of 10 ns
  (assumed).
- 2026-12-16: reference step 0.2 ns, because `idmax` of ngspice depends on the step:
  in the variant above 2.20 A at 10 ns and 1.93 A at 0.2 ns; LoHuWiKa gives 1.93 A.
- 2026-12-16: the MOSFET model has no avalanche, so 175 V is a numeric test value.
