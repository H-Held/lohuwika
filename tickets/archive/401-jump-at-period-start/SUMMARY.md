# 401 - Summary

- Result: a pulse and a `wifi` burst without rise time have the value after the jump at every start of a period.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `345f4845`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | the end of the last of a limited number of pulses stays `low` | as before |

## Tests

`t401_c1_c2_value_at_the_start_of_a_period`, `t401_c3_wifi_at_the_start_of_a_burst`; both fail with the old formula (C4). By calculation 248 of 499 starts were wrong.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `345f4845` (Linux, local; one batch with 399 to 402) | 4647 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no browser here; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI run 53020366479 at `345f4845` | Linux, Windows, cargo deny: success |

## Test changes

None.
