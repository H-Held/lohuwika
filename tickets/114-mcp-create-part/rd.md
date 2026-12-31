# 114 - MCP tool: create a new part (LoHuWiKa library, KiCad symbol and footprint, manufacturer reference layout)

- Status: in-progress
- Difficulty: hard (three outputs that must agree: library TOML, symbol, footprint; validation by libcheck and KiCad)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/114-mcp-create-part
- Merge into: dev
- Needs: 021 (lohuwika-mcp MCP core on `dev`), 101 (`reference_layout` library field on `dev`)
- Related: studio#018 (part editor), 102 (apply reference layout), 106 (`power_states`)
- Decision: none
- Version impact: Y

## Goal

An AI (or Henry) shall create a new component in one step: LoHuWiKa part data
for simulation, KiCad symbol and footprint, and, if the manufacturer shows
an example layout, that layout stored with the part so 101/102 can use it.

## Requirements

- R7: `create_part` needs permission level `edit` (021 R6);
  `get_part_template` needs `read`. (assumed)
- R1: MCP tool `create_part` with input: `id` (`generic_*`), `compatible`
  (real part numbers), category, pins (number, name, type), model data per
  the library schema, `package` (IPC-7351 name such as `SOIC-8_3.9x4.9mm_P1.27mm`,
  or explicit pad list), optional `reference_layout` (as 101 R3), optional
  `power_states` (106).
- R2: Outputs into the project library (path from MCP config): part TOML,
  KiCad symbol in a project `.kicad_sym`, footprint `.kicad_mod` (generated
  from the IPC name or the pad list). Existing files are never overwritten;
  same id: error.
- R3: Validation before writing: `lohuwika-libcheck` on the TOML, pin numbers
  of symbol and footprint match the part pins; KiCad loads symbol and
  footprint (kicad-cli check). Any error: nothing written.
- R4: Tool result lists the written files, the libcheck summary and, when
  `reference_layout` is given, a line `reference layout stored (<source>)`.
- R5: MCP tool `get_part_template(category)` returns an empty input skeleton
  with all required fields for that category, so an AI can fill it.
- R6: Datasheet data only as facts with source reference (document,
  revision, section); the tool rejects fields with more than 300 characters of
  free text in `source` (no copied datasheet text).

## Edge cases and errors

- Id exists: MCP error `E1430` `part '<id>' already exists in <file>`.
- Id not `generic_*`: `E1431` `part id must start with 'generic_'`.
- Pin mismatch between symbol and footprint: `E1432` `pin '<n>' in symbol but not in footprint`.
- Unknown IPC package name: `E1433` `unknown package '<name>'; give a pad list`.
- `source` text too long: `E1434` `source text over 300 characters; cite, do not copy`.

## Affected areas

- lohuwika-mcp MCP server (021) new tools; footprint generator module; `docs/api/mcp.md`; `CHANGELOG.md`.

## Out of scope

- 3D models. Fetching datasheets from the internet.

## Decisions and assumptions

- 2026-12-11: Henry: "maybe sogar mit hinterlegten Hersteller-Beispiel-Layout" → optional `reference_layout` input.
- 2026-12-11: E1430 to E1439 reserved (assumed).
- 2026-12-21: `create_part` writes files, so it needs level `edit`.
