# 214 - Summary

- Result: the 4 golden cases of TC-137-1 match closed solutions that no simulator made. Golden
  files and a new engine run are both checked. No engine change, no golden change.
- Merged into: dev
- Version impact: none
- Last complete progress: commit `2fef3ed`, `tickets/214-golden-crosscheck-tc137/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | All 4 cases analytic, no ngspice | 3 cases are voltage dividers per switch state, `models_gate_driver_gate` is one RC |
| 2026-12-22 | Backward Euler tolerance: strict bound for every step sequence, no free factor | nothing to tune; derivation in `engine-golden/crosscheck/README.md` |
| 2026-12-22 | Values compared from 2 largest steps after an event, event time itself within 1 | as in `rd.md` |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-core --release --locked --test golden_crosscheck` | `7 passed; 0 failed; 0 ignored`, 0.06 s |
| `cargo test -p lohuwika-core --release --locked --test golden` | `3 passed; 0 failed; 0 ignored` |
| `cargo clippy -p lohuwika-core --all-targets --locked -- -D warnings`, `cargo fmt --all --check` | pass |
| CI on `2fef3ed` (full run: Linux, Windows, cargo deny) | pass |

C5, C9, C10 do not apply: no ngspice case, no mismatch.

## Test changes

None. New test only.

## Not verified, open points

- `models_gate_driver_gate`: the bound allows up to 0.050 V near `s = tau` (first order method,
  1 ns steps, `tau` = 44 ns). Finer errors there are not seen.
