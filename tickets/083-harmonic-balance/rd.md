# 083 - Periodic steady state by harmonic balance (`.hb`)

- Status: in-progress
- Difficulty: expert (Newton in frequency domain, device evaluation via FFT, convergence)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/083-harmonic-balance
- Merge into: dev
- Needs: none
- Related: 030 (shooting; compare both), 060 (FFT code), 061 (OP as start), 065
- Decision: none
- Version impact: Y

## Goal

Steady state of periodically driven circuits (rectifiers, mixers,
amplifiers with distortion, converters with fixed frequency) without
simulating thousands of periods. Alternative to shooting (030); good for
weakly nonlinear and high-Q circuits.

## Requirements

- R1: `.hb <f0> <harmonics>` (one tone), result: amplitude and phase per
  harmonic for every node; CSV `harmonic,freq_hz,<node>_mag,<node>_phase...`.
- R2: Time waveform of one period from the harmonics: `--hb-time <file>`.
- R3: Start from OP (061 if merged, else engine DC start); Newton on the
  harmonic balance equations; devices evaluated in time domain by FFT
  (2·harmonics+1 points or more, oversampling 4).
- R4: Same result as a long transient run (or 030) within 0.5 % of
  fundamental amplitude on test circuits.
- R5: Docs `docs/api/hb.md`: method, when to prefer shooting (strongly
  nonlinear, switching) or HB.

## Edge cases and errors

- No convergence in 100 Newton steps: `error E1150: .hb did not converge (residual <r>)`, exit 1; hint `try more harmonics or shooting (030)`.
- Harmonics < 1 or > 1000: `error E1151: .hb harmonics must be 1 to 1000`, exit 1.
- Source not periodic with f0 (e.g. other frequency): `error E1152: source <s> frequency <f> is not a harmonic of <f0>`, exit 1.

## Affected areas

- `crates/lohuwika-core/` (HB solver), `crates/lohuwika-math/` (FFT, block Jacobian), CLI, docs, `CHANGELOG.md`.

## Out of scope

- Multi-tone HB, oscillators (autonomous HB).

## Decisions and assumptions

- 2026-12-09: Release: later (Henry). Error range E1150–E1159 (assumed).
