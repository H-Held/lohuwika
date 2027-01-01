# 114 - Summary

- Result: MCP tools `create_part` (part file, KiCad symbol and footprint into the library of the project) and `get_part_template`.
- Merged into: dev. Version impact: Y.
- Last complete progress: commit `cce7e8a5`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | option `--library <dir>` is the "path from MCP config" | the server has no config file |
| 2026-12-31 | `library.toml` is written when there is none; one that is there has to list the part | `lohuwika run --library` needs it |
| 2026-12-31 | a symbol is added to `kicad/lohuwika.kicad_sym`, the old text stays | R2 wants one library of the project |
| 2026-12-31 | the footprint of a known package that is there is used as it is | parts share packages; nothing is overwritten |
| 2026-12-31 | E1432 also for a pad without a pin and a role of `reference_layout` without a pad | R3: the numbers have to match |
| 2026-12-31 | `source` may be a text: title of an estimate | eval C12 gives a text |
| 2026-12-31 | no data files in the input | the check would read any file of the user |
| 2026-12-31 | no wait for `lohuwika-mcp confirm`, as `layout_config_set` | nothing is overwritten |
| 2026-12-31 | pads calculated by IPC-7351 level B from JEDEC lead sizes | no copy of a footprint library |

## Tests

C1, C2, C4 to C14: `crates/lohuwika-mcp/tests/create_part.rs` (19) with a stand-in for `kicad-cli`. C3 with the real one of KiCad 10.0.8:
14 packages and their symbols load (12 s); the pictures were looked at. The pads of the SOIC-8 are calculated by hand in the test.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `cce7e8a5` (Linux, local; one batch with 074, 023, 376, 377) | 4510 passed, 4 failed, 30 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52888894688 at `cce7e8a5` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

Not checked: a made board with these pads; the real `kicad-cli` on Windows.

## Test changes

TC-114-1, TC-114-2: the tool lists of `mcp_stdio` and `pcb_edit` get the two new tools, see [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).

## Open points

`nng::tests::listening_sends_nothing` fails now and then beside other tests: LoHuWiKa#376, done in the same batch.
