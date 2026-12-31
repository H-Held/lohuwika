# 023 - MCP tools: images of schematic sheets and PCB areas

- Status: in-progress
- Difficulty: hard (kicad-cli output handling, SVG to PNG, coordinate mapping for zoom, several KiCad versions)
- Task: INT-10
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/023-mcp-render
- Merge into: dev
- Needs: LoHuWiKa#021: lohuwika-mcp core with MCP server, token and permission levels
- Related: eda#002, LoHuWiKa#024
- Decision: none
- Version impact: Y

## Goal

The AI can look at the design: one schematic sheet, the whole schematic, and a
zoomed area of the PCB, to check the layout visually. Plan: section 2 of
[KICAD_FORK.md](../../docs/integration/KICAD_FORK.md), "KiCad 10 path": PCB copy
by IPC `SaveCopyOfDocument` into a temporary folder, then `kicad-cli`, then PNG
inside `lohuwika-mcp`. The user's files are never written.

## Requirements

- R1: Tool `render_schematic_sheet(sheet, scale)` (level `read`): PNG of one
  sheet. `sheet` is a sheet name, path or page number.
- R2: Tool `render_schematic_all(scale)`: one PNG per sheet plus the sheet list.
  A hierarchy of N sheets gives N images.
- R3: Tool `render_board_layers(layers, area, scale)`: PNG of the chosen layers.
  `area` is `{x_mm, y_mm, width_mm, height_mm}` in board coordinates. Without
  `area` the whole board. The image shows exactly this area (zoomed in).
- R4: Tool `render_board_3d(side, zoom, rotation)`: PNG from `kicad-cli pcb
  render`.
- R5: Every answer carries the image, the KiCad version, the exact `kicad-cli`
  arguments used, the area in mm, the pixel size and `source`:
  `live` or `saved file`.
- R6: The PCB image is of the live board (copy through IPC). The schematic
  image is of the saved file on plain KiCad 10 (`source: saved file`) with the
  warning `schematic may have unsaved changes; the image shows the saved file`.
  With eda#002 the live schematic is used (`source: live`).
- R7: Image size limit 2048 x 2048 px. Temporary files are removed after each
  call, also after an error.
- R8: SVG to PNG with a permissively licensed Rust crate (`resvg` planned).
  Record its licence in `THIRD_PARTY.md`.

## Edge cases and errors

- `kicad-cli` not found: `kicad-cli not found: install KiCad 10 or set KICAD_CLI`.
- Sheet not found: `sheet '<sheet>' not found; sheets: <list>`.
- Area outside the board: `area (<x>, <y>, <w>, <h>) mm is outside the board
  (<x0>, <y0>, <x1>, <y1>) mm`.
- Area empty or width or height 0 or less: `area must have positive width and
  height`.
- Layer unknown: `layer '<layer>' not found; layers: <list>`.
- `scale` gives more than 2048 px: `image would be <w> x <h> px; maximum is
  2048 x 2048`.
- Board or schematic not open and no file given: `no open document`.

## Affected areas

- `crates/lohuwika-mcp/`, `THIRD_PARTY.md`, `docs/api/`.

## Out of scope

- Before/after renders around AI steps (INT-13 rest). Highlighting nets in an
  image. Image through KiCad IPC jobs (KiCad 11, upstream only).

## Decisions and assumptions

- 2026-12-03: crop by setting the SVG `viewBox` to the requested area. (assumed;
  verify that `kicad-cli pcb export svg` with `--page-size-mode 2` gives board
  coordinates with a known offset. If it does not, export with `--fit-page-to-board`
  and compute the offset from the board bounding box.)
- 2026-12-03: `kicad-cli sch export svg` writes one file per sheet (assumed; verify).
