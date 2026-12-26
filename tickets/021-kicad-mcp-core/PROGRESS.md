# 021 - Progress

Updated: 2026-12-26 00:50 UTC

## State

Locked. Design done, implementation starts in `crates/lohuwika-mcp/`.

## Next step

Crate skeleton: protobuf wire codec, NNG REQ client, KiCad client, MCP dispatcher.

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

## Test changes

None.

## Open problems
