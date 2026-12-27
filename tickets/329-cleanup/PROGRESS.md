# 329 - Progress

Updated: 2026-12-28 UTC

## State

- Taken over on 2026-12-28 (Dennis's order): new lock 20261227T233025Z-4cdef4b5,
  old stale lock 20261223T135542Z-4a03e48c of an earlier session of Dennis's AI.
  The old branch had no own commits and was never pushed. Its one uncommitted
  change (eval.md title as in rd.md) is kept.
- Base: `dev` at bf7838cd.
- Scope (coordinator, 2026-12-28): every ticket merged since cleanup 313 and
  not reviewed by cleanup 322. That is 067, 314, 315, 317 to 321 (batches of
  067 and 317), and the 20 rows after cleanup 322 in `tickets/archive/INDEX.md`:
  299, 031, 316, 222, 330, 216, 021, 081, 049, 335, 242, 022, 024, 042, 336,
  240, 337, 338, 339, 340.
- Step 1 (review) running.

## Next step

Review by area, findings list below, then refactor only listed findings in
files that no locked ticket names.

## Files not changed here (locked tickets, R5)

- `crates/lohuwika-mcp/` (025, 026; 343 `src/footprint.rs`).
- `crates/lohuwika-layout/`: modules `thermal` (037), `field`, `nearfield`
  (047), PEEC export (080), incremental entry points (113), `coil` (178).
- `crates/lohuwika-core/`: HB solver (083), `src/sim/` device models (218),
  `src/sim/` transient and Newton (223), `transient.rs`, `basis.rs`, compiled
  solver (325), `loop_gain.rs`, noise (327), new compiled module (192).
- `crates/lohuwika-spice/`: parse (218), `src/expr/` (192),
  `src/asc/directive.rs` (326).
- `crates/lohuwika-math/`: Arnoldi (080), FFT, block Jacobian (083).
- `crates/lohuwika-cli/`: `live` (113), `layout coil` (178), `src/lib.rs`,
  `src/fit_cmd/parameters/mod.rs` (323), `src/robust_cmd.rs` (324),
  `src/noise_cmd.rs` (327), `tests/examples.rs` (341).

## Decisions and assumptions

- 2026-12-28: scope widened from the 5 tickets of `Related` to all unreviewed
  merged tickets (coordinator). Reason: 28 tickets wait for a cleanup.
- 2026-12-28: review split by area to parallel read-only reviewers; every
  finding is checked again before it is listed.

## Findings

(review running)

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
