# 023 - Summary

- Result: MCP tools `render_schematic_sheet`, `render_schematic_all`, `render_board_layers`, `render_board_3d`: PNG images for the AI.
- Merged into: dev. Version impact: Y.
- Last complete progress: commit `cce7e8a5`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | no `file` argument | the tools show the project open in KiCad, like `run_erc` |
| 2026-12-31 | all sheets are drawn, the wanted one is picked by file name | `--pages` of `kicad-cli sch export svg` 10.0.8 gives only the root sheet |
| 2026-12-31 | `kicad-cli` gets only copies | it writes a `.kicad_prl` next to its input |
| 2026-12-31 | a missing or cut sheet is an error | `kicad-cli` leaves it out without a word |
| 2026-12-31 | `scale` is pixels per mm and may be left out | an AI rarely knows the paper size |
| 2026-12-31 | an area has to touch the board; without an outline every area is allowed | R of the ticket names only areas outside |
| 2026-12-31 | `resvg` without text, fonts and raster images | KiCad draws text as lines |
| 2026-12-31 | the size in the answer comes from the PNG | in 3D KiCad 10.0.8 gives 1264 x 928 px when asked for 1280 x 960 |

## Tests

`crates/lohuwika-mcp/tests/render.rs`: 10 with a stand-in for `kicad-cli`, 3 with the real one of KiCad 10.0.8 (by hand, all passed): area exact to
the pixel, 3 and 7 sheets, cut sheets, 3D. The real one found a wrong form of `--rotate`; the stand-in refuses it too now. The PNG part is
tested in `src/render.rs` on every system. C20: no test compares `THIRD_PARTY.md` with `Cargo.lock`; the rows were made from `cargo tree`.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `cce7e8a5` (Linux, local; one batch with 074, 114, 376, 377) | 4510 passed, 4 failed, 30 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52888894688 at `cce7e8a5` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

Not checked: a KiCad with a window (C13, C14 with a stand-in for its API); the real `kicad-cli` on Windows.

## Test changes

TC-023-1: the tool list of `mcp_stdio` gets the four tools, see [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).
