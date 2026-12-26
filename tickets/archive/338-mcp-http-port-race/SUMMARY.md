# 338 - Summary

- Result: `lohuwika-mcp` test `mcp_http::c2_other_addresses_are_refused_before_any_socket` no longer races for its
  port. It bound `127.0.0.1:0`, dropped the listener and bound the same port again (`mcp_http.rs:197`). In between
  any other socket (another test thread or binary, an outgoing connection) could take the port: `AddrInUse`. Now
  the first listener is held for the whole test. No retry.
- Product: `http::bind` and `control::start` bind once and read the port; they have no such race.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `5ff3e33e`, `tickets/338-mcp-http-port-race/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | Reproduce in `unshare -rn` with `ip_local_port_range` 40000 to 40007 and 4 loops that bind and release `127.0.0.1:0` | Own network namespace: the ports of the shared machine stay untouched; few ports make the race likely |
| 2026-12-26 | Hold the first listener (TC-338-1) | Deterministic; the port stays taken on 127.0.0.1 as the test needs (R3) |

## Rejected approaches

- Retry the second bind: hides the race, as the ticket says.
- A fixed port: collides with other processes.

## Tests

| Command | Result |
|---|---|
| Stress before the fix: c2 test binary 200 times with `--exact` in the namespace | `runs=200 failed=7 addrinuse_at_197=7`, each `panicked at crates/lohuwika-mcp/tests/mcp_http.rs:197:66` `AddrInUse` |
| Same stress after the fix, 1000 runs | `runs=1000 failed=0 addrinuse_at_197=0` |
| `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo deny check` | ok; ok; `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo test --workspace --release --locked --no-fail-fast` at `e379228d` (dev merged) | 3868 passed, 4 failed, 25 ignored (275 binaries); the 4 are the known `lohuwika-layout --test field` browser tests (`no headless browser`), no Chromium on this machine |
| CI run 51964866576 at `e379228d` | cargo deny green. Linux: `mcp_http` green; 1 other failure, `kicad_cli::tests::timeout_kills_the_whole_group` `cannot start kicad-cli .../hang: Text file busy (os error 26)` (`kicad_cli.rs:197`). Windows: `project_sidecar` green after 337; `lohuwika-libcheck --test charge` 4 failed (`charge.rs:50`, `:73`, `:83`, `:91`). Both not touched here, see open points |

## Test changes

- TC-338-1: c2 holds its first listener instead of binding the port twice. Recorded at the test,
  [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md), the board and the commit trailer.

## Open points

- `lohuwika-mcp` `kicad_cli::tests::timeout_kills_the_whole_group` is flaky: the test writes a script and runs it
  while other test threads fork; a child can hold the write handle, so `exec` gives `ETXTBSY`. Needs a bug ticket.
- `lohuwika-libcheck --test charge` fails on Windows (4 tests, output text not matched; line endings likely). It
  ran on Windows only now, because CI stopped at `project_sidecar` before 337. Needs a bug ticket.
- `lohuwika-cli` `tests/examples.rs:83` also releases a free port and hands it to a child in a config: the same
  race is possible there.
