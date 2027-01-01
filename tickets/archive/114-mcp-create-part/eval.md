# 114 - MCP tool: create a new part - Eval

## Setup

`cargo build --release --locked`; MCP server of 021 started against a temp
project; `kicad-cli` (KiCad 10) on PATH. Session `--allow read,edit` unless a
check says otherwise.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2, R4 | positive | `create_part` op-amp, `SOIC-8_3.9x4.9mm_P1.27mm` | TOML, symbol and footprint written; result lists 3 files and libcheck `0 errors` |
| C2 | R2 | negative | same call again | `E1430` `part 'generic_...' already exists in ...`, files unchanged (hashes) |
| C3 | R3 | positive | `kicad-cli` loads the symbol and footprint | exit 0 |
| C4 | R3 | negative | pins 1..8 in symbol, footprint pad list 1..7 | `E1432` `pin '8' in symbol but not in footprint`, nothing written |
| C5 | R1 | negative | id `opa_test` | `E1431` `part id must start with 'generic_'` |
| C6 | R1 | negative | package `FOO-99` | `E1433` `unknown package 'FOO-99'; give a pad list` |
| C7 | R4 | positive | with `reference_layout` | line `reference layout stored (...)`; 101 `--reference` on a test board reads it |
| C8 | R4 | negative | without `reference_layout` | no such line |
| C9 | R5 | positive | `get_part_template("opamp")` | JSON with all required fields of the schema |
| C10 | R5 | negative | `get_part_template("nope")` | MCP error with the list of categories |
| C11 | R6 | negative | `source` with 400 characters | `E1434` `source text over 300 characters; cite, do not copy` |
| C12 | R6 | positive | `source` "Datasheet X rev C, section 7.3" | accepted |
| C13 | R7 | negative | session `--allow read` calls `create_part` | `permission denied: tool create_part needs level edit, session has read`; no file written |
| C14 | R7 | positive | session `--allow read` calls `get_part_template("opamp")` | template returned |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).
