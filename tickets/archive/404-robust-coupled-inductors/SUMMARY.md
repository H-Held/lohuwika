# 404 - Summary

- Result: `robust` simulates `open` and `short` of a coupled inductor with its coupling. Before, every such fault was a break with E1452 without a simulation.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `44f84793`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | the inductor stays, the resistor comes beside it | a short in one winding is seen by the others |

## Tests

C1: transformer with k = 0.9, short of the secondary: the primary current passes a limit of 55 mA and breaks one of 50 mA; `1 V / (L (1 - k^2)) 10 us` is 52.6 mA, without the short 10 mA. C2: open
primary: no current, no voltage at the secondary. C3: `t404_c3_faults_of_coupled_coils`. C4: `t404_a_coupled_inductor_stays`. All three tests fail with the old rule.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `44f84793` (Linux, local; one batch with 360, 362, 403, 404) | 4692 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no browser here; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI run 53027177833 at `44f84793` | Linux, Windows, cargo deny: success |

## Test changes

None.
