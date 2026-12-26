# 338 - Progress

Updated: 2026-12-26 15:05 UTC

## State

- Branch created from `origin/dev`.
- Cause found: `c2_other_addresses_are_refused_before_any_socket` binds `127.0.0.1:0`, drops the listener, then
  binds the same port again (`mcp_http.rs:190` to `:197`). Between drop and bind any other socket on the machine
  (another test thread, another test binary, an outgoing connection with an ephemeral port) can take the port.
- Product code binds once and reads the port (`http::bind`, `control::start`): no such race there.

- Reproduced (R1): stress in `unshare -rn`, `ip_local_port_range` 40000 to 40007, 4 Python loops that bind and
  release `127.0.0.1:0`, the c2 test binary 200 times with `--exact`: 7 failed, all with
  `panicked at crates/lohuwika-mcp/tests/mcp_http.rs:197:66` and `AddrInUse`.
- Fixed (R2): the test keeps the first listener and reads its port; no second bind, no retry. Same stress, 1000
  runs: 0 failed. Assertions unchanged (R3): exit 2, exact texts, no token files. TC-338-1.
- CHANGELOG (Z), TASKS INT-10 updated.

## Next step

Full run in the shared lock, CI, merge.

## Decisions and assumptions

- 2026-12-26: reproduction in `unshare -rn` with `ip_local_port_range` of a few ports. Why: it does not touch the
  ports of the shared machine and makes the race likely.

## Tests

| Command | Result (summary line) |
|---|---|
| stress before the fix, 200 runs | `runs=200 failed=7 addrinuse_at_197=7` |
| stress after the fix, 1000 runs | `runs=1000 failed=0 addrinuse_at_197=0` |
| `cargo test --release --locked -p lohuwika-mcp` | all binaries ok; `mcp_http`: `8 passed; 0 failed` |

## Test changes

- TC-338-1: c2 holds its first listener instead of binding the port twice. Evidence: stress above. Recorded at
  the test, TEST_CHANGES.md, board, commit trailer.

## Open problems

- `lohuwika-cli` `tests/examples.rs:83` has the same pattern (free port, released, handed to a child in a
  config). Not in scope; list in SUMMARY.md.
