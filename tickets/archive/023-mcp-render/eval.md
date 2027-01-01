# 023 - MCP render tools - Eval

## Setup

Real KiCad 10.0.8 and its `kicad-cli`, copy of a hierarchical `demos/` project.
Check images with a script that reads PNG size and compares to a stored
reference with a tolerance (reference images in the ticket's test folder).
Fake IPC server for the error tests.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `render_schematic_sheet` for the root sheet | valid PNG; matches reference within tolerance |
| C2 | R1 | negative | `render_schematic_sheet` with sheet `nope` | `sheet 'nope' not found; sheets: <list>`; no PNG |
| C3 | R2 | positive | `render_schematic_all` on a project with 3 sheets | 3 PNG files and the sheet list |
| C4 | R2 | negative | same with a corrupt `.kicad_sch` (cut in the middle, copy) | KiCad's error text returned; no partial images; original file SHA-256 unchanged |
| C5 | R3 | positive | `render_board_layers` for `F.Cu` and `Edge.Cuts` with area (20, 20, 10, 10) | PNG shows only that area; pixel ratio equals 1:1 for width and height; matches reference |
| C6 | R3 | negative | same with area (1000, 1000, 10, 10) | `area (1000, 1000, 10, 10) mm is outside the board (<x0>, <y0>, <x1>, <y1>) mm` |
| C7 | R3 | negative | area width 0 | `area must have positive width and height` |
| C8 | R3 | negative | layer `Nope.Cu` | `layer 'Nope.Cu' not found; layers: <list>` |
| C9 | R4 | positive | `render_board_3d` side `top`, zoom 1 | valid PNG, not empty |
| C10 | R4 | negative | `side` `left-up` | error names the allowed values from `kicad-cli pcb render --help` |
| C11 | R5 | positive | any render call | answer has image, KiCad version, arguments, area, pixel size, `source` |
| C12 | R5 | negative | any render call with `KICAD_CLI` pointing to a missing file | `kicad-cli not found: install KiCad 10 or set KICAD_CLI`; no image |
| C13 | R6 | positive | change a board by IPC without saving, render | image shows the change; `source: live` |
| C14 | R6 | negative | change a schematic without saving (plain KiCad), render | image shows the old state; text `schematic may have unsaved changes; the image shows the saved file`; `source: saved file` |
| C15 | R7 | positive | `scale` 1 on a normal board | at most 2048 x 2048 px |
| C16 | R7 | negative | `scale` giving 5000 px | `image would be 5000 x <h> px; maximum is 2048 x 2048`; no file made |
| C17 | R7 | positive | after every call above | temporary folder empty or gone |
| C18 | R7 | negative | force an error in the middle of a call | temporary folder still removed |
| C19 | R8 | positive | `cargo deny check` or the licence check of the repository | passes with the new crate |
| C20 | R8 | negative | `THIRD_PARTY.md` row removed in a temporary copy | the licence check in the repository fails (if no such check exists, say so in `SUMMARY.md`) |

## Required tests

- `cargo test -p lohuwika-mcp`, plus all fast tests.

## Done when

- All checks and required tests pass.
