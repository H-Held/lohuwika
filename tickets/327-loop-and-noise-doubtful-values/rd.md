# 327 - Bug: `.loop` with few points gives a wrong margin, `.noise` gives nonsense for a gain of 0, both without a message

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/327-loop-and-noise-doubtful-values
- Merge into: dev
- Needs: none
- Related: 239, 066, 322
- Decision: none
- Version impact: Z

## Goal

(B6) Three poles with gain 20 and `.ac lin 2 100 100k`: phase margin +25.1485 deg and no gain margin; `.ac dec 1 1 100k` gives the right
-25.1485 deg and -7.9588 dB. The docs name the limit, the program says nothing. (B8) `.noise` with a gain that is only rounding error
gives `inoise` 2.4e14, `inf`, 1.9e12; the notice counts only 2 of 5 frequencies. Full netlists and outputs: `docs/reviews/2026-12-23-322-cleanup.md`.

## Requirements

- R1: `.loop` gives the right margins or a warning when the phase between two points is not certain.
- R2: `.noise` treats a gain below its rounding error as 0, with the notice that exists for 0.

## Edge cases and errors

- No warning for the usual 10 and more points per decade.
- Real, very small gains (-200 dB) stay values.

## Affected areas

- `crates/lohuwika-core/src/loop_gain.rs`, `crates/lohuwika-core/src/sim/circuit/` (noise), `crates/lohuwika-cli/src/noise_cmd.rs`, docs of both.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: 
