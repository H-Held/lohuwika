# 223 - Bug: Newton fails when current commutates through inductances and a freewheel diode

- Status: in-progress
- Difficulty: expert (convergence at switching events, unclear cause)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/223-newton-commutation
- Merge into: dev
- Needs: none
- Related: 169 (Newton fails at t=0, diode string), 170 (hard short on inductive line), 171 (device bypassing, dropped), 221
- Decision: [closed: A](../../decisions/closed/2026-12-22-223-k1-led-current-limit.md)
- Version impact: Z

## Goal

A real LED channel (power FET, freewheel diode, LED strip, wiring inductances
`Lkp`, `Lkm`, `Lstr`, 24 V, gate pulse 80 kHz 50 % or 140 ns) stops with Newton
failure or step-count limit at start or at switching. ngspice runs the same
circuit. Source: gap list of the Lichtmodul v1.3 part library (Henry, 2026-12-21), item L15.

Messages seen (`.ic v(rail)=24 v(ledp)=24`, `uic`, max step `0.5n`, `reltol=1e-3 abstol=1e-9`):
- K1 80 kHz: `Newton iteration failed; decrease max-step or relax tolerances (t=1.35000002e-05 s, dt=3.23e-16 s)` (same with `--fast=2`)
- K2 140 ns: same at t=1.35000001e-05 s, dt=3.67e-16 s
- K3 turn-off 24 V: `maximum step count 6000000 exceeded at t = 4.224871e-10 s`
- K4 turn-off 30 V: Newton failed at t=1.91095881e-10 s, dt=4.5e-17 s
- Without `uic`/`.ic`: fails at t = 0. FET replaced by 0.02 Ω: start ok, fails at 10 µs. Without diode: step count limit at 1.8 ns.

## Requirements

- R1: Repro netlists K1–K4 (`repro/cir/`) and the project part library
  (`repro/lib/`) in `crates/lohuwika-cli/tests/data/regress_223/` (parts are
  Henry's project files).
- R2: K1–K4 run to their end time, exit 0, within 60 s each (release).
- R3: K1 `.meas` results (window 188.5 to 201 us) match the ngspice values of
  `repro/ERGEBNIS.md` within 1 %: `iled` 1.120 A, `vdsmax` 24.90 V, `vgmax`
  11.69 V.
- R4: Cause found and written in `SUMMARY.md` (which element and why).
- R5: The diagnostic variants (no `uic`, FET as 0.02 Ω, no diode) also run.

## Edge cases and errors

- A circuit that really has no solution must still stop with today's Newton
  message (no silent wrong result). Existing negative tests of 169/170 stay.

## Affected areas

- `crates/lohuwika-core/src/sim/` (transient, Newton), test data

## Out of scope

- VDMOS model (221).

## Decisions and assumptions

- 2026-12-21: repro files (K1–K4 netlists, project parts, ngspice values in `ERGEBNIS.md`) in `repro/` of this ticket (Henry). Builder copies them to the test data folder of R1.

- 2026-12-21: time limit 60 s per case = medium class (assumed).
- 2026-12-21: no ngspice CSV exists; R3 and C4 use the values of `repro/ERGEBNIS.md` (no rail voltage recorded there). The ngspice netlists differ in method and part models; 1 % assumed reachable (steady state S24 differs by 0.12 %).
