# 334 - lohuwika-mcp against a real KiCad - Eval

## Setup

KiCad 10.0.8 with the API on. Linux and Windows. Build `cargo build -p lohuwika-mcp`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `real_kicad` test against running KiCad | passes, prints `KiCad 10.0.8 (unmodified KiCad)` |
| C2 | R1 | negative | same with the API switched off | fails with `no supported KiCad: KiCad is not running or its API is disabled` |
| C3 | R2 | positive | record and compare with the fixture | only `kicad_token` differs; recorded fixture committed; `cargo test -p lohuwika-mcp` passes |
| C4 | R2 | negative | change one byte of the recorded `version_10_0_8` in a copy | `fixture_responses_decode` fails |
| C5 | R3 | positive | Windows `serve --stdio`, `get_status` | `kicad.status` `ok`, version `10.0.8` |
| C6 | R3 | negative | Windows, KiCad closed | `kicad.message` `KiCad is not running or its API is disabled` |
| C7 | R4 | positive | `icacls` on both token files and the state folder | one entry, the current user |
| C8 | R4 | negative | `icacls` with an added entry for `Users` on a copy, then start with that folder as `--state-dir` | start refused, exit 1, message starts with `lohuwika-mcp: error: unsafe state folder <dir>: ` and names `access entries instead of 1` |
| C9 | R5 | positive | `run_drc` on a board with 3 known violations, `run_erc` on a schematic with one unconnected pin | counts equal a `kicad-cli` run by hand; field names as in `docs/api/mcp.md` |
| C10 | R5 | negative | `run_drc` on the clean demo board; `run_erc` after an unsaved change | `clean: true`, no tool error; warning `schematic may have unsaved changes; ERC ran on the saved file` |
| C11 | R5 | positive | project with a custom `.kicad_dru` rule that one item violates | that finding is reported, same count as `kicad-cli` on the original project |
| C12 | R5 | negative | SHA-256 of all project files before and after both tools | equal except `<project>.kicad_prl` (if KiCad wrote it) |
| C24 | R12 | positive | `real_kicad_activity_polling`, select and drag a footprint | passes; `select` then `move` line with both positions within 1 s |
| C25 | R12 | negative | `lohuwika-mcp watch`, pan and zoom for 5 s; select a symbol in the schematic | no line printed |

## Required tests

- `cargo test -p lohuwika-mcp`, plus all fast tests.

## Done when

- All checks pass. Both runs noted in `SUMMARY.md`.
