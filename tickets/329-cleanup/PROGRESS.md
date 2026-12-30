# 329 - Progress

Updated: 2026-12-30 UTC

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
- Steps 1 (review) and 2 (refactor) done. Step 3: no performance finding.
  Step 4: one test comment fixed, no test merged or removed.
- Follow-up tickets 344 to 356 on `dev` (c77d79b3).

- 2026-12-30: taken over on Dennis's order, new lock (old: 20261227T233025Z-4cdef4b5). `dev` at 5e3aeed5
  merged without conflict. Diff of the earlier session read again: every change keeps the behaviour, no file in
  the `Affected areas` of a locked ticket. Nothing dropped.

## Next step

Full run and CI on this commit, summary, merge.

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
- 2026-12-28: `docs/TASKS.md` not changed: the ticket has `Task: none`, and no
  task row names a cleanup.
- 2026-12-28: review split by area to parallel read-only reviewers; every
  finding is checked again before it is listed.

## Findings

Full list with file, kind and result: [docs/reviews/2026-12-28-329-cleanup.md](../../docs/reviews/2026-12-28-329-cleanup.md).

- Fixed here (12): 335-1, 335-2, 335-3, 335-5, 339-1, 242-2, 242-4, 242-8,
  240-3, 319-1, 031-4, 336-1 (comment only).
- Bugs (17): new tickets 344 to 354; security 021-1 and 022-1 in 351.
- Missing tests: ticket 355. lohuwika-mcp findings (crate locked): ticket 356.
- Kept or skipped with reason: rest of the list in the report.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo test --release --locked -p lohuwika-libformat -p lohuwika-libcheck -p lohuwika-spice -p lohuwika-route -p lohuwika-cli -- --skip speed_medium --skip speed_slow` | 2603 passed, 0 failed, 13 ignored |

## Test changes

None.

## Open problems
