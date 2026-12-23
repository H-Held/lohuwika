# 284 - Kelvin: wrong sign with `--dc` for a turned measuring part; tap depends on pieces; `--save-config` in a failed call

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/284-kelvin-sign-and-pieces
- Merge into: dev
- Needs: none
- Related: 086, 269, 034, 278
- Decision: none
- Version impact: Z

## Goal

Three findings in the layout tools.

1. `layout kelvin --dc` gives -220.75 % instead of 20.75 % when the measuring part is turned by 180 degrees and lies on the
   current nets. Shunt R1 (5 mOhm, pads 1.4 x 3.4 mm at x = 26.95 VBUS and 33.05 VOUT, y = 20), J1 at (18, 20), J2 at (42, 20), 3 mm
   load tracks, 10 A. Sense tracks 0.25 mm: VBUS (23,20)-(23,29)-(29,29)-(29,26) to U1.1; VOUT
   (37,20)-(37,23)-(31,23)-(31,26) to U1.2. Turned: U1.1 at x = 31, U1.2 at x = 29, tracks to match. Cause: `shunt_error` orders
   the two taps by the distance of the sense pads to the element pads, not by their net.
2. The tap depends on the pieces of a track that turns back on itself on the shunt pad: VOUT
   (30.35,28)-(30.35,22.9)-(32.1,22.9)-(33.55,19.35)-(33.5,19.45), 0.5 mm. Whole: tap at (33.5, 19.45), 16.18 %. Last piece cut at
   (33.5477, 19.3546): (33.55, 19.35), 19.12 %.
3. `layout decoupling <board> --assign C1:U1 --save-config --compare` without a baseline ends with E0704 but has written the config.

## Requirements

- R1: Straight and turned board give the same error in 1.
- R2: Whole and cut track give the same tap and length in 2, also for random boards with up to three corners on the pad.
- R3: In 3. no file changes when the call fails.

## Edge cases and errors

- A shunt with reversed current keeps its sign rule.

## Affected areas

- `crates/lohuwika-layout/src/kelvin.rs`, `lib.rs`, `docs/layout/kelvin.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 278 (B2, B5, B6); a cleanup does not fix bugs.
