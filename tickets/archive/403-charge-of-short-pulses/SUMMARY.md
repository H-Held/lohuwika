# 403 - Summary

- Result: the error of a step counts inside of a pulse that is shorter than a millionth of the largest step too. The charge of a 2 ns pulse is within 0.1 % (before up to 6.3 % off).
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `44f84793`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | steps are taken without a look at their error from 1 % of the time to the next event on, at most a millionth of the largest step as before | between close corners the old limit was larger than the pulse; a lower limit must stay, else a jump never ends |
| 2026-12-31 | the limit for a step that does not converge stays | not part of the fault |

## Tests

C1, C2: `t403_the_charge_of_a_short_pulse` (0 and 1 s, largest steps 1 s, 1 ms and 1 us, `trap` and `gear`) and `t400_c1_...` (3600 s). By hand all cases 1.9991 to 2.0000 V; before 1.8748 to 2.0000 V.
C3: suite50 with one and all cores: same bytes (100 of 100). C4: with the old rule both tests fail.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `44f84793` (Linux, local; one batch with 360, 362, 403, 404) | 4692 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no browser here; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI run 53027177833 at `44f84793` | Linux, Windows, cargo deny: success |

## Test changes

TC-403-1: smaller limit for `trap` in `t400_c1_...`.
