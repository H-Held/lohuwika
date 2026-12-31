# 377 - `run_erc` writes the `.kicad_prl` of the user - Eval

## Setup

Stand-in for `kicad-cli` that writes a `.kicad_prl` next to its input, as the real one does. For C4 the real `kicad-cli` of KiCad 10.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `run_erc` on a project with an own `.kicad_prl` | hashes of all files of the project are unchanged |
| C2 | R1 | negative | the same without `.kicad_prl` | no new file in the project folder; the test fails with the old code |
| C3 | R3 | negative | a sheet below the root is cut in the middle | the error names the sheet file |
| C4 | R2 | positive | real `kicad-cli`: ERC of the original and of the copy | the same findings |

## Required tests

- `cargo test -p lohuwika-mcp`

## Done when

- C1 to C4 pass; docs and CHANGELOG (Z).
