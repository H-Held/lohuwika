# 110 - Layout check: stray field of inductors into nearby traces - Eval

## Setup

`cargo build --release --locked`. Generated test boards: one victim trace
5 mm from an inductor; variants per construction, gap position, spiral with
and without plane.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R5 | positive | drum unshielded vs toroid | ratio 80 within factor 2 (40..160) ; moved to 290 on 2026-12-23, limit unchanged |
| C2 | R5 | positive | outer vs centre gap | ratio 24 within factor 2 |
| C3 | R5 | positive | spiral with vs without plane | reduction 93 % ±5 points |
| C4 | R5 | negative | test helper: swap the two variants of C2 | test detects ratio < 1 and fails |
| C5 | R3 | positive | conductor 1 gap width from the gap | finding `gap_too_close` |
| C6 | R3 | negative | conductor 4 gap widths away | no `gap_too_close` |
| C7 | R3 | positive | spiral over a plane cut-out | finding `spiral_no_ground` |
| C8 | R1 | negative | `--victims NOPE` | exit 1, `error E1380: net 'NOPE' not on the board` |
| C9 | R1 | positive | no victims configured | exit 0, `stray: no victim nets configured` |
| C10 | R2 | negative | inductor without construction | finding `no_construction_data: L1`, skipped |
| C11 | R4 | positive | board with 12 victim segments | 10 worst listed, sorted |
| C12 | R6 | positive | `--compare` toroid vs drum board | toroid board `better` |
| C13 | R2 | positive | one drum inductor, ripple 1 A at 500 kHz, victim 5 mm | induced voltage equals the dipole hand value ±20 % |
| C14 | R4 | negative | board with 3 victim segments | 3 listed (not padded to 10) |
| C15 | R6 | negative | `--compare` board with itself | `same` |
| C16 | R3 | positive | `gap_position = outer_leg`, victim 8 mm away | finding `outer_gap` |
| C17 | R3 | negative | same, victim 15 mm away | no `outer_gap` |
| C18 | R3 | positive | toroid with `winding_return = outside` | finding `toroid_return_outside` |
| C19 | R3 | negative | toroid with `winding_return = top` | no `toroid_return_outside` |
| C20 | R3 | negative | PCB spiral over a solid plane | no `spiral_no_ground` |
| C21 | R5 | positive | toroid return top vs outside | induced voltage outside / top > 10 ; moved to 290 on 2026-12-23, limit unchanged |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).
