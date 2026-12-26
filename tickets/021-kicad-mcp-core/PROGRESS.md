# 021 - Progress

Updated: 2026-12-26 02:00 UTC

## State

Implementation and docs done; review findings fixed (whole-exchange time limits, state
folder owner check, panic guard, growing IPC buffer, socket owner check). Waiting for the
full test run (machine lock queue).

## Next step

Full run, SUMMARY, archive, merge. Follow-up ticket for the real KiCad run.

## Decisions and assumptions

- 2026-12-26: No MCP SDK crate. MCP subset (`initialize`, `ping`, `tools/list`,
  `tools/call`) as own JSON-RPC code on `serde_json`; HTTP server own code on
  `std::net` with strict limits. Reason: the official Rust SDK pulls an async
  runtime and a web framework; the subset is small and every security check stays
  visible in our code.
- 2026-12-26: No protobuf or NNG crate. KiCad IPC = NNG REQ/REP over a Unix socket
  (Windows: named pipe) with protobuf messages; own minimal wire codec. Fixture
  bytes made with `protoc` from the KiCad 10.0.8 proto files (independent encoder).
- 2026-12-26: KiCad is not installed on this machine. The fixture is built from
  the proto definitions, not recorded. Real KiCad run: open point.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-mcp` (debug) | 32 + 14 + 8 + 24 + 5 doc passed, 1 ignored (`real_kicad`) |
| `cargo clippy -p lohuwika-mcp --all-targets --target x86_64-pc-windows-gnu -- -D warnings` | pass (Windows compile only, no linker here) |

## Test changes

None.

## Open problems
