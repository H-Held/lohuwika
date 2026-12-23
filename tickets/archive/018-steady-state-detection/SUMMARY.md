# 018 - Summary

- Result: `lohuwika run --steady <signal>|auto` tells when a circuit has settled and repeats its cycle,
  with the period; `--steady-stop` ends the run there. Rust: module `pattern`, `Settings::pattern`,
  `SimResult::pattern`. Docs: [docs/api/steady.md](../../../docs/api/steady.md)
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/018-steady-state-detection/PROGRESS.md` on the ticket branch, the
  commit before the archive commit

## Decisions

- 2026-12-22: the detector reads the rows that both solvers hand out (`RowSink`), not a hook in each
  loop. The new method `RowSink::done` has a default, so other receivers do not change.
- 2026-12-22: the level follows the last period. R2 wanted the first window; there a converter still
  starts up and the level would lie outside of the later signal.
- 2026-12-22: messages have the form of the other codes, `lohuwika: error E0320: ...` and
  `warning W0320: ...`, not `error[E0320]` as in `eval.md`.
- 2026-12-22: `--steady` is refused with `.step`, `--mc`, `--wc`, `--cosim`, `--power`, `--reuse`;
  `--cache` is off, because a stored result has no report.
- 2026-12-22: options without `--steady` are usage errors, as R1 wants for `--steady-stop`.
- 2026-12-22: `buck.cir` settles after 0.3 to 0.5 ms, not 1 ms. It has a snubber and a diode capacitance:
  without them the engine gives 8e9 V at the switching node (see open points).

## Rejected approaches

- Mean of several periods as `period_s`: not closer on drifting outputs.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test steady` (C1 to C22) | `18 passed; 0 failed` |
| `cargo test --release -p lohuwika-core --lib pattern` | `5 passed; 0 failed` |
| C15: CSV of the 5 circuits with a cycle, SHA-256 against the base `8ba1c69` | equal |
| C16: `buck.cir` with 40 ms, user time, median of 11 runs, one core | base 0.948 s, new 0.957 s (+0.9 %), with `--steady` 0.964 s |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2327 passed 0 failed 16 ignored (batch of 018 033 041 072 078) |

## Test changes

None.

## Open points

- The period on a slow output that still drifts was up to 0.6 % off with other filter values. `buck.cir`
  was chosen without ringing, so that C1 holds on `v(out)`. Gate and switching nodes give it exactly.
- An ideal switch and diode without capacitance around an inductor give voltages of 8e9 V at the
  switching node without a message. Not part of this ticket; related to 223.
- `settled` compares neighbouring periods only, 031 and 173 must not take it for the final value.
