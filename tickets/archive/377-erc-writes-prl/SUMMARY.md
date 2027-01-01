# 377 - Summary

- Result: `run_erc` checks a copy of the schematic. The project keeps its `.kicad_prl`.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `cce7e8a5`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | the library tables of the copy have the project folder instead of `${KIPRJMOD}` | the libraries are not copied |
| 2026-12-31 | a missing or cut sheet is an error | R3; `kicad-cli` leaves it out |
| 2026-12-31 | names of sheets in files of KiCad 6 and 7 are read too | they worked before |

## Tests

C1, C2: `t377_c1_c2_erc_writes_nothing_into_the_project`; it fails when `kicad-cli` gets the original. C3: `t377_c3_a_cut_sheet_is_an_error`. C4 with the real
`kicad-cli` of KiCad 10.0.8 (by hand): 108 findings, the same for original and copy.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `cce7e8a5` (Linux, local; one batch with 074, 114, 023, 376) | 4510 passed, 4 failed, 30 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52888894688 at `cce7e8a5` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

Not checked: a real file of KiCad 6 or 7 (the unit test `sheets_of_old_and_new_files` has a made one); nested library tables with `${KIPRJMOD}` in them.

## Test changes

TC-377-1, see [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).
