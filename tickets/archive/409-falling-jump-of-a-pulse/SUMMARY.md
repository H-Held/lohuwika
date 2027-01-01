# 409 - Summary

- Result: a pulse without fall time, and a burst of `wifi` without rise time, have the value after the jump at the end, in every period.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `da708531`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | a jump counts as reached when it is at most 0.1 ps (late in a run 8 units in the last place) away: `jump_reached` | the tolerance of the corners; one rule for start and end, `Waveform` and `wifi` |

## Tests

C1, C3: `t409_a_falling_jump_has_the_value_after_it` (500 periods, 8 pulses, also a sawtooth and a pulse as long as the period). C4: `t409_the_end_of_a_burst_without_rise_time`.
C2: both fail with the old code. C5: suite50 with one and all cores: same bytes (100 of 100).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `da708531` (Linux, local; one batch with 406, 408, 409) | 4713 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no browser on the machine), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 53040832549 at `da708531` | Linux, Windows, cargo deny: success |

## Test changes

None.
