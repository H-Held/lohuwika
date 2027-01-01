# 074 - Summary

- Result: `lohuwika session` runs a netlist step by step over JSON-RPC on stdin and stdout and changes values on the way.
- Merged into: dev. Version impact: Y.
- Last complete progress: commit `cce7e8a5`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | a new value ends the run, `Transient::resume` goes on from its snapshot | a run borrows its circuit; the matrix factors of the old value are wrong |
| 2026-12-31 | `stop` ends the session, also during an `advance` | studio#012 R4 |
| 2026-12-31 | the end time of `.tran` is no limit | a live run has no end |
| 2026-12-31 | `restore` brings the values of `set_param` back and drops later snapshots | their samples are gone |
| 2026-12-31 | `dc` of a source with a constant value can change too | studio#012: slider for a source |
| 2026-12-31 | new codes E1110 to E1115, -32001 to -32007 | block of the ticket |
| 2026-12-31 | after the end of the input, earlier requests get 0.7 s | C9 wants the end within 1 s, `session < file` has to work |

## Tests

C1 to C15: `crates/lohuwika-cli/tests/session.rs` (23). Engine: `crates/lohuwika-core/tests/stepwise.rs` with 9 combinations of method and
step control. A first full run found the missing row of `lohuwika session` in `docs/TEST_PAIRS.md`; fixed, then all again. The second one found
`step074_c06_progress_comes_every_100_ms` too strict: a step sends `progress`, then looks for `stop`, so the time of the answer can be equal to the
last one (21 of 128 runs under load). The new test of this ticket takes equal times now.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `cce7e8a5` (Linux, local; one batch with 114, 023, 376, 377) | 4510 passed, 4 failed, 30 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52888894688 at `cce7e8a5` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

Not checked: the side of the Studio (studio#012).

## Test changes

None.
