# 341 - Progress

Updated: 2026-12-26 16:30 UTC

## State

- Branch created from `origin/dev`.
- Cause: `run_without_endpoint` binds `127.0.0.1:0`, drops the listener and writes the port into the copy of
  `cosim.toml`. The test needs a port where nothing listens (E1020 `cannot connect`). In the gap any other socket
  can bind and listen on that port; then `lohuwika` connects and the error is another one.
- `support::closed_port()` (LoHuWiKa#153) already binds a port without `listen` and holds it: a connection is
  refused, no other socket gets the port.

## Next step

Stress reproduction in an own network namespace (as 338), then use `closed_port()`.

## Decisions and assumptions

- 2026-12-26: reuse `support::closed_port()`. Why: bound and held for the whole run, refused connections,
  already used by other tests; no product change.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None yet.

## Open problems
