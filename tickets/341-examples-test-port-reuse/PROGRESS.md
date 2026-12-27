# 341 - Progress

Updated: 2026-12-28 (session restart)

## State

- Branch created from `origin/dev`.
- Cause: `run_without_endpoint` binds `127.0.0.1:0`, drops the listener and writes the port into the copy of
  `cosim.toml`. The test needs a port where nothing listens (E1020 `cannot connect`). In the gap any other socket
  can bind and listen on that port; then `lohuwika` connects and the error is another one.
- `support::closed_port()` (LoHuWiKa#153) already binds a port without `listen` and holds it: a connection is
  refused, no other socket gets the port.

- R1: stress in `unshare -rn`, `ip_local_port_range` 40000 to 40015, 4 Python loops that bind, listen 2 ms and
  release `127.0.0.1:0`; `examples --exact examples_run` 60 times: 28 failed with `esp32-demo: exit code 1:
  lohuwika: error E1028: endpoint u1: connection lost while waiting for a reply to 'hello'`.
- R2: `run_without_endpoint` uses `support::closed_port()`, held until the run ends. No retry, no product change.
  Same stress, 100 runs: 0 failed.
- R3: same checks (E1020 with that port). TC-341-1 recorded; CHANGELOG (Z).

- 2026-12-28: the session was interrupted on 2026-12-26 about 17:30 UTC before the full run and restarted by
  the coordinator. Same lock. `dev` unchanged since `45f69330`; the branch contains it.

## Next step

Full run in the shared lock, CI, merge.

## Decisions and assumptions

- 2026-12-26: reuse `support::closed_port()`. Why: bound and held for the whole run, refused connections,
  already used by other tests; no product change.

## Tests

| Command | Result (summary line) |
|---|---|
| stress before the fix, 60 runs | `runs=60 failed=28` |
| stress after the fix, 100 runs | `runs=100 failed=0` |
| `cargo test --release --locked -p lohuwika-cli --test examples` | `test result: ok. 10 passed; 0 failed` |

## Test changes

- TC-341-1: the port of the copied `cosim.toml` comes from `support::closed_port()`. Recorded at the test,
  TEST_CHANGES.md, board, commit trailer.

## Open problems
