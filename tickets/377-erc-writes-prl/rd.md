# 377 - `run_erc` writes the `.kicad_prl` of the user

- Status: in-progress
- Difficulty: easy (the copy of the schematic comes with 023)
- Task: INT-10
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/377-erc-writes-prl
- Merge into: dev
- Needs: none
- Related: 024, 023 (copy of a schematic with all sheets; in the same batch, never without it)
- Decision: none
- Version impact: Z

## Goal

`run_erc` leaves the project as it is, as `docs/api/mcp.md` promises. It runs `kicad-cli sch erc` on the original schematic. With a
`.kicad_pro` next to it, `kicad-cli` 10.0.8 writes `<project>.kicad_prl`: a new file, or the old one with default values. That file holds the
view of the user (visible layers, selection filter).

Seen 2026-12-31: a `.kicad_prl` with other content was replaced, `.kicad_pro` and `.kicad_sch` stayed the same.

## Requirements

- R1: `run_erc` runs on a copy of the schematic with all its sheets in the private temporary folder. No file of the project changes and none
  is added.
- R2: Findings, positions, UUIDs and the named schematic file of the answer stay as they are.
- R3: A sheet file that cannot be read is an error that names it. `kicad-cli` skips it without a word.

## Edge cases and errors

- Sheet files outside of the project folder (`../shared/a.kicad_sch`), a sheet used twice.
- The symbol and footprint library tables of the project (`sym-lib-table`, `fp-lib-table`) and `.kicad_dru` have to be in the copy, else the
  ERC reports other findings.

## Affected areas

- `crates/lohuwika-mcp/src/checks.rs`, `render.rs`, `docs/api/mcp.md`, `CHANGELOG.md`.

## Out of scope

- The live schematic (eda#002).

## Decisions and assumptions

- 2026-12-31: found while testing LoHuWiKa#023.
