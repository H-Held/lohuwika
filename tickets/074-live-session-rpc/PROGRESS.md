# 074 - Progress

Updated: 2026-12-31 01:30 UTC

## State

Done: code, tests, docs, changelog. All checks C1 to C15 have a test in `crates/lohuwika-cli/tests/session.rs`; the engine part is tested in `stepwise.rs` with 9 combinations of method and step control.

## Next step

Batch with the other bug tickets, full run, CI, merge.

## Decisions and assumptions

- 2026-12-31: a run borrows its circuit, so a new value ends the run and `Transient::resume` starts another one from its snapshot. Matrix factors of the old value are dropped.
- 2026-12-31: `stop` ends the session (studio#012 R4 needs that), also during an `advance`.
- 2026-12-31: the end time of `.tran` is no limit: a live run has no end.
- 2026-12-31: `restore` brings the values of `set_param` back too, and drops later snapshots: their samples are gone.
- 2026-12-31: `dc` of sources with a constant value can change too (studio#012: slider for a source).
- 2026-12-31: new codes E1114 (signal) and E1115 (load) from the block of the ticket; -32005 to -32007.
- 2026-12-31: after the end of the input, earlier requests get 0.7 s: C9 asks for the end within 1 s, and `session < file` should work.

## Test changes

None.
