# 323 - Progress

Updated: 2026-12-29 23:00 UTC

## State

Code, tests and docs are done: options of `run` that need `.tran` are refused without it, `--write-params` is checked before the fit. `origin/dev` of 2026-12-28 is merged.

- 2026-12-29: everything is committed and pushed. CI run 52628584070: Linux and `cargo deny` green. Windows: only the 5 tests of `lohuwika-mcp --test mcp_http` fail, as on `dev` (LoHuWiKa#342). Cargo stops there, so the crates after `lohuwika-mcp` did not run on Windows.

## Next step

Merge `dev`, full test run (all time classes), `SUMMARY.md`, merge into `dev`. Waits for LoHuWiKa#342: until then Windows CI is red.

## Decisions and assumptions

None recorded by the earlier session; see the commits.

## Tests

| Command | Result (summary line) |
|---|---|
| CI, see State | Linux green |

## Test changes

None, only new tests.

## Open problems

- Not run here: the full run with `speed_medium` and `speed_slow`.
