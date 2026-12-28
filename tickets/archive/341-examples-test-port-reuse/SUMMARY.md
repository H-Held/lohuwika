# 341 - Summary

- Result: `lohuwika-cli` `examples::examples_run` no longer races for the "no endpoint" port of
  `examples/esp32-demo`. `run_without_endpoint` bound `127.0.0.1:0`, dropped the listener and wrote the port into
  the copy of `cosim.toml`. Another socket could bind and listen on it in the gap; then `lohuwika` connected and
  failed with E1028 instead of E1020. Now the port comes from `support::closed_port()` (LoHuWiKa#153): bound without
  `listen` and held until the run ends, so a connection is refused and no other socket gets the port. No retry.
- Product: no change needed; the address comes from `cosim.toml` as before.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `d623256b`, `tickets/341-examples-test-port-reuse/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | Reproduce in `unshare -rn` with `ip_local_port_range` 40000 to 40015 and 4 loops that bind, listen 2 ms and release `127.0.0.1:0` | Own network namespace, the shared machine's ports stay untouched; listening churners make the wrong connection visible |
| 2026-12-26 | Reuse `support::closed_port()` (TC-341-1) | Existing helper with `socket2` (already a dev-dependency), used by other tests; same check as before (R3) |
| 2026-12-28 | Session restarted after an interruption on 2026-12-26 about 17:30 UTC; same lock | `dev` had not changed; the full run was done after the restart |

## Rejected approaches

- A listener that accepts and closes: `lohuwika` would see a lost connection, not E1020; the check would change.
- Retry with another port: hides the race.

## Tests

| Command | Result |
|---|---|
| Stress before the fix: `examples --exact examples_run` 60 times in the namespace | `runs=60 failed=28`: `esp32-demo: exit code 1: lohuwika: error E1028: endpoint u1: connection lost while waiting for a reply to 'hello'` |
| Same stress after the fix, 100 runs | `runs=100 failed=0` |
| `cargo test --release --locked -p lohuwika-cli --test examples` | `test result: ok. 10 passed; 0 failed` |
| `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo deny check` | ok; ok; `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo test --workspace --release --locked --no-fail-fast` at `d623256b` (dev included) | 3915 passed, 4 failed, 26 ignored (276 binaries); the 4 are the known `lohuwika-layout --test field` browser tests (`no headless browser`), no Chromium on this machine |
| CI run 52186997633 at `d623256b` | Linux and cargo deny green; `examples` green on Windows. Windows: 1 failure, `lohuwika-mcp` `footprint::tests::library_tables` (`footprint.rs:1518`, path separators), ticket 343 |

## Test changes

- TC-341-1: the port of the copied `cosim.toml` comes from `support::closed_port()`. Recorded at the test,
  [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md), the board and the commit trailer.

## Open points

- None from this ticket.
