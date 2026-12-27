# 024 - MCP DRC and ERC tools - Eval

## Setup

Real KiCad 10.0.8, copy of `demos/` boards: one clean board, one board made to
have 3 known violations in a temporary copy (clearance, unconnected, track
width).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `run_drc` on the board with 3 violations | 3 findings with type, description, position, UUIDs; counts match `kicad-cli` run by hand |
| C2 | R1 | negative | `run_drc` on the clean board | `clean: true`, empty list; tool result is not an error |
| C3 | R1 | negative | `run_drc(severity="loud")` | `severity must be one of all, error, warning` |
| C4 | R2 | positive | `run_erc` on a schematic with one unconnected pin | 1 finding with position |
| C5 | R2 | negative | `run_erc` on plain KiCad after an unsaved change | warning `schematic may have unsaved changes; ERC ran on the saved file` |
| C6 | R3 | positive | SHA-256 of the board and schematic files before and after | equal |
| C7 | R3 | negative | inspect the `kicad-cli` arguments of every run (log) | neither `--save-board` nor `--refill-zones` appears |
| C8 | R4 | positive | board with findings | tool result is ok and `clean: false` |
| C9 | R4 | negative | `KICAD_CLI` points to a script that exits 1 with stderr `boom` | tool error containing `boom` |
| C10 | R5 | positive | normal run | finishes within 120 s |
| C11 | R5 | negative | `KICAD_CLI` points to a script that sleeps 130 s | after 120 s error `DRC did not finish within 120 s`; child process killed |
| C12 | R1 | negative | `kicad-cli` prints invalid JSON (stub) | `cannot read DRC report: <reason>`; no findings |
| C13 | R1 | negative | no board open | `no open document` |
| C14 | R1 | positive | project with a custom rule in `.kicad_dru` that only one item violates, `run_drc` | that violation is reported, same count as `kicad-cli` on the original project |

## Required tests

- `cargo test -p lohuwika-mcp`, plus all fast tests.

## Done when

- All checks and required tests pass.
