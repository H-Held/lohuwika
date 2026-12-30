# 290 - Progress

Updated: 2026-12-30 19:50 UTC

## State

Done as Henry decided (A). New optional key `winding_return_radius` of `[inductor]`, ring model for the winding and its return wire,
tests with the parts and the geometry of the source, docs. Drum against toroid 64 (40 to 160), outside against top 14.4 (above 10).

## Next step

Merge `dev`, full run, CI, merge.

## Decisions and assumptions

- 2026-12-30: the radius of the turn around the ring follows from `stray_dipole` (area of one turn). So one new key is enough.
- 2026-12-30: round turns instead of dipoles when the key is there: 3.6 mm from the middle a turn of 2.46 mm is no dipole. With
  dipoles the ratio is 10.7.
- 2026-12-30: both turns at half height. The source gives no height. Its voltage with the wire on top (0.0044 nH) is that of the
  model with equal heights (0.0044 nH). With the wire on top 0.2 to 0.9 mm higher the ratio is 31 to 92 for the long side along
  the track and 6 to 240 for the short side.
- 2026-12-30: the source takes 79.5 without a return wire, so the test does too.
- 2026-12-30: `library/parts` stays: generic values for 10 uH and 22 uH, not those of the two 4.7 uH parts. The dipole of the
  library drum (4e-4 m²) is used for the small drum, as in Henry's check (64).
- No constant was set to reach a ratio (R2).

## Tests

| Command | Result |
|---|---|
| `cargo test --release --locked -p lohuwika-layout --test stray` | 34 passed |
| `cargo test --release --locked -p lohuwika-libcheck --test winding_return` | 2 passed |

## Test changes

None. Only comments of C1 and C21 of 110 name the new tests.

## Open problems

- The source is a simulation. Nothing is measured.
