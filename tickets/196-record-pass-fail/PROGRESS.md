# 196 - Progress

Updated: 2026-12-21 13:45 UTC

## State

Started. Read rd, eval, 195, 197, 112, 054 SUMMARY, code of `measure.rs`, `table.rs`,
`lib.rs` (`simulate`), `step_cmd.rs`.

## Next step

Stream evaluator in `lohuwika-spice` (`measure/stream.rs`), row sink in core, `--record none`
in CLI.

## Decisions and assumptions

- 2026-12-21: batch `evaluate` stays untouched; stream evaluator is a second implementation
  with the same float operations in the same order. Equality proven by tests (bits).
  Why: numerics rule (no change of evaluation order in existing results).

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
