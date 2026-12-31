# 400 - Summary

- Result: corners of PULSE, PWL and interference sources are found late in a run too; `linexact` starts its line behind a corner that is too close to be an event.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `345f4845`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | tolerance 8 units in the last place of the time, early in a run as before | the sum of the steps is off by some units; runs without such corners keep their bytes |
| 2026-12-31 | C1: the area is measured as charge in a capacitor, limit 2e-3 with `gear`, 0.15 with `trap` | the printed time has 10 digits; `trap` loses up to 6 % of the charge at any time of a run, also before this ticket: new ticket 403 |

## Tests

`t400_c1_...`, `t400_c2_...`, `t400_c3_...` (command line), `t400_c4_...` (unit). With the old tolerance all four fail (C6). Suite50 and the golden files: same bytes (C5).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `345f4845` (Linux, local; one batch with 399 to 402) | 4647 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no browser here; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI run 53020366479 at `345f4845` | Linux, Windows, cargo deny: success |

## Test changes

None.
