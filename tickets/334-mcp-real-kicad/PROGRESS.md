# 334 - Progress

State 2027-01-01: Linux part done with a real KiCad 10.0.8 (Arch package, own X server, mouse by `xdotool`), merged into `dev`. Windows open.

| Check | Result |
|---|---|
| C1, C2 (R1) | ok |
| C3 (R2) | ok: only `kicad_token` differs; the recorded answers are in `kicad-10.0.8-session.txt` |
| C4 (R2) | ok: with one changed byte `fixture_responses_decode` fails |
| C9 (R5) | ok: 7 findings with a thin track, missing outline and open connections; ERC with a removed wire; types and counts equal `kicad-cli` by hand |
| C10 (R5) | ok: board with only an outline is `clean: true`; warning about unsaved changes is there |
| C11 (R5) | ok: own rule for the via diameter in `.kicad_dru` is reported, same count as by hand |
| C12 (R5) | ok: SHA-256 of all project files equal before and after `run_drc` and `run_erc` |
| R5, rest | `kicad-cli` is found with a `PATH` without it. With the project window and an unsaved empty schematic editor `run_erc` finds the project |
| R6 | `real_kicad_edit` passes; 7 times Ctrl+Z undo the 7 calls one by one; `R98` on B.Cu, mirrored, 90 degrees. Fault found and fixed, see below |
| R7 | same fields as `kicad-10.0.8-board.txt`, only ids, token and paths differ; during a move of all items `run_drc` gives `KiCad is busy and cannot respond to API requests right now` |
| R12 | Linux done on 2026-12-30 (LoHuWiKa#026) |
| C5 to C8, C24, C25 on Windows | open |

- Fault, fixed with `t334_a_turned_rectangle_stays_on_its_footprint`: with an angle that is no multiple of 90 degrees the rectangles of a
  footprint (courtyard, outline on `F.Fab`) were moved and turned twice.
- `eeschema` started alone answers no request (`no handler available for request of type kiapi.common.commands.Ping`). The schematic has to be
  opened from the project window. Written in `docs/api/mcp.md`.
- Not checked: the text `lohuwika-mcp: <tool>` in an undo list (seen only in the recorded `EndCommit`); KiCad closing during
  `kicad_get_version`; a project from `demos/` (own test project used instead); which files `SaveCopyOfDocument` writes, beyond the
  `project_files` in the answer (`.kicad_pro`, `.kicad_dru`).
- Next: Windows checks, then archive.
