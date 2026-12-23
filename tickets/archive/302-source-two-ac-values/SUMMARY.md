# 302 - Summary

- Result: the last of two `ac` values on a `V` or `I` line counts, as with `dc`; its phase too.
  Docs: [ac-analysis.md](../../../docs/api/ac-analysis.md#lines).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/302-source-two-ac-values/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the value is kept once at the end of the source line, in `waveform` | `ac.rs` stays as it is, 239 and 066 change it |
| 2026-12-23 | `ac 1 ac 0` is E1160 | the last value is 0, nothing drives the circuit |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-spice`, fast tests | 290 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-cli --test ac_analysis --test test_pairs --test sources --test dc_sweep --test op`, fast tests | 93 passed; 0 failed |
| `--test ac_analysis t302` with the old `sources.rs` | 0 passed; 2 failed: C1 gives 3 for 2 |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| full local run | 3348 passed 0 failed 17 ignored (batch of 239 066 301 302 017) |

Checks: C1 passed: 2; C2 passed: `v1: invalid number 'x'`.

## Test changes

None, only new tests.

## Not verified, open points

- `speed_medium`, `speed_slow`, `cargo deny check` and Windows were not run by the agent of this ticket.
