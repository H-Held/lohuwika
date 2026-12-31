# 114 - Progress

- State: code of both tools written (`crates/lohuwika-mcp/src/create_part/`), not built yet.
- Next step: build, tests C1 to C14 (`crates/lohuwika-mcp/tests/create_part.rs`), docs, CHANGELOG, TEST_PAIRS.

## Decisions and assumptions

| When | What | Why |
|---|---|---|
| 2026-12-31 | option `--library <dir>` is the "path from MCP config" | the server has no config file, only options |
| 2026-12-31 | files: `parts/<id>.toml`, `kicad/lohuwika.kicad_sym`, `kicad/lohuwika.pretty/<package>.kicad_mod`; `library.toml` is written when there is none | `lohuwika run --library` needs the manifest |
| 2026-12-31 | a symbol is added to the project `.kicad_sym`, the old entries stay byte for byte | R2 wants one library of the project |
| 2026-12-31 | the footprint of a known package that is there is used as it is | several parts share a package; nothing is overwritten |
| 2026-12-31 | E1432 also for a pad without a pin and for a role of `reference_layout` without a pad | R3: the numbers have to match |
| 2026-12-31 | `source` may be a text: title of an estimate | eval C12 gives a text |
| 2026-12-31 | no data files (`file`) in the input | the check would read any file of the user |
| 2026-12-31 | no wait for `lohuwika-mcp confirm`, as `layout_config_set` | only new files, KiCad's open documents stay |
| 2026-12-31 | pads from IPC-7351 level B and JEDEC sizes, calculated | no copy of a footprint library |

## Tests

None run yet.
