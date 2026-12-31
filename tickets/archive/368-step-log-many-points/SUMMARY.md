# 368 - Summary

- Result: `.step dec` and `.step oct` with very many points give E1050 at once. A tiny range with up to 4e9 points ends at once too.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `a8d3489f`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | above 3e6 points per decade the step factor comes from squaring | R3. Its last bits differ from before, but such sweeps took more than 1 s |
| 2026-12-31 | the bisection stops when nothing is between its limits, a product stops at the base | same bits, less time |
| 2026-12-31 | `stop / start` above 1.8e308 is counted by two logarithms | before, the count overflowed |

## Tests

Two new tests got no answer in 5 s on the old code. `t368_values_keep_their_bits` compares with bits calculated by the old rule outside of the program.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `a8d3489f` (Linux, local) | 4427 passed; 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, run in CI); 25 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI [52870620210](https://github.com/H-Held/lohuwika/actions/runs/52870620210) at `a8d3489f` | Linux, Windows, cargo deny: success |

## Test changes

None.
