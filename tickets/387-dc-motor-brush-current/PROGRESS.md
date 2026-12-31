# 387 - Progress

- 2026-12-31: Seen again: 12 V, `l_winding=100 +brush_drop +coulomb_friction +thermal`, `.tran 10u 1m`: 8.64e-4 A of 0.211 A missing. With `+brush_drop` alone 4.6e-8 A.
- 2026-12-31: `Bbrush` is a voltage source now, its voltage is that of the new net `brush`. There the current of the winding meets the curve of the brushes (1 pS, 1 MS). The equations are the same, but the rest of the solver is some nV at the brushes instead of a current that gets lost. Same run: 1e-10 A.
- 2026-12-31: Speeds and currents of 7 circuits differ from before by less than 1e-6. `library-test` of the part: 7 passed, `brush_drop` unchanged. Output without `+brush_drop` has the same bytes.
- 2026-12-31: `generator::` and `motors::` 64 passed.

## Test changes

- TC-387-1: `dc_motor_rules` allows 1 nA instead of 1 mA between the pins.
