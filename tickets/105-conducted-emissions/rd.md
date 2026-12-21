# 105 - Conducted emissions: LISN, receiver detectors, limit lines

- Status: blocked
- Difficulty: hard (EMI receiver behaviour: RBW, quasi-peak and average detectors; long runs for 150 kHz resolution)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/105-conducted-emissions
- Merge into: dev
- Needs: 060 (FFT of transient results on `dev`)
- Related: 104 (interference sources), 047 (near field), 031 (period cache shortens runs)
- Decision: none
- Version impact: Y

## Goal

EMC goes both ways: besides immunity (104), Henry wants to see what a
switching circuit puts back into the mains or a DC supply, compared with
the usual limit lines, before the lab test.

## Requirements

- R1: Library parts `generic_lisn_50uh` (50 µH, 50 Ω, as CISPR 16-1-2, for
  CISPR 32) and `generic_lisn_5uh` ((5 µH + 1 Ω) ∥ 50 Ω, artificial network for
  CISPR 25) for AC and DC lines; one per line.
- R2: `lohuwika emi <result> --probe <node> [--detector peak,qp,avg] [--limit cispr32-b|cispr32-a|cispr25-5|<file>] [--period <s>] [--json <file>] [--png <file>]`.
  Band 150 kHz to 30 MHz, RBW 9 kHz (Band B).
- R3: Detectors: peak, quasi-peak (charge 1 ms, discharge 160 ms, meter
  160 ms, as CISPR 16-1-1 Band B) and average, computed from the time
  signal, not only from the FFT magnitude. Quasi-peak needs at least 1 s of
  signal (assumed, detector settling): `--period <s>` repeats the last period
  of the run until then; without it and with a shorter run, quasi-peak is
  `not available` with `notice: quasi-peak needs at least 1 s of signal; use
  --period <s>`, other detectors run.
- R4: Limit lines as data files (frequency, limit dBµV, detector), shipped for
  CISPR 32 class A and B (mains port) and CISPR 25 class 5; own file accepted.
- R5: Output: spectrum plot with limits, list of the 10 worst margins
  (frequency, level, limit, margin dB), verdict PASS/FAIL per detector.
  Usable as a check source for the PDF report (096). Output names the network
  the limit assumes: `limit <name> assumes <lisn part>` (`cispr25-5`:
  `generic_lisn_5uh`, `cispr32-*`: `generic_lisn_50uh`).
- R6: Example `examples/emi-buck/`: buck converter with input filter on a
  LISN; one run with filter, one without; the filter improves the worst
  margin by at least 20 dB.

## Edge cases and errors

- Run shorter than needed for the RBW: exit 1, `error E1350: run length <t> s too short for RBW 9 kHz; need at least <tmin> s`.
- Probe node not in the result: exit 1, `error E1351: node '<n>' not in result '<file>'`.
- Unknown limit name: exit 2, `error E1352: unknown limit '<name>'; use cispr32-a, cispr32-b, cispr25-5 or a file`.

## Affected areas

- `library/` LISN part; `crates/lohuwika-cli` subcommand `emi`; limit data files; `docs/api/emi.md`; `CHANGELOG.md`.

## Out of scope

- Radiated emissions. 30 MHz to 1 GHz.

## Decisions and assumptions

- 2026-12-11: Detector and limit values from CISPR 16/25/32 as facts; no copied text or figures.
- 2026-12-11: E1350 to E1359 reserved (assumed).
- 2026-12-21: CISPR 25 measures with a 5 µH network (verify against CISPR 25), so 50 µH alone gives wrong verdicts. |50 Ω ∥ (1 Ω + j·2π·1 MHz·5 µH)| = 26.2 Ω. 60 dBµV is 1 mV rms. Quasi-peak time constants need about 1 s of signal (assumed); a switching transient that long is not practical, so the last period is repeated.
- 2026-12-21: 1 Ω in series with the 5 µH added: the automotive network is (5 µH + 1 Ω) ∥ 50 Ω (two secondary sources; standard not opened).
