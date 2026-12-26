# 338 - Progress

Updated: 2026-12-26 14:35 UTC

## State

- Branch created from `origin/dev`.
- Cause found: `c2_other_addresses_are_refused_before_any_socket` binds `127.0.0.1:0`, drops the listener, then
  binds the same port again (`mcp_http.rs:190` to `:197`). Between drop and bind any other socket on the machine
  (another test thread, another test binary, an outgoing connection with an ephemeral port) can take the port.
- Product code binds once and reads the port (`http::bind`, `control::start`): no such race there.

## Next step

Stress reproduction in an own network namespace with a narrow port range, then the fix: keep the first listener.

## Decisions and assumptions

- 2026-12-26: reproduction in `unshare -rn` with `ip_local_port_range` of a few ports. Why: it does not touch the
  ports of the shared machine and makes the race likely.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None yet.

## Open problems
