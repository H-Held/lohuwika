# 251 - HTML report shows the folder of included files

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: cleanup 250
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/251-html-report-folder
- Merge into: dev
- Needs: none (071 on `dev`)
- Related: 071, 249, 250
- Decision: none
- Version impact: Z

## Goal

The page of `run --report html` is made to be shared. It shows the netlist without its folder, but an
error or warning about an included file or a library part shows the whole folder of that file, for
example the home folder with the user name.

## Requirements

- R1: No message on the page holds an absolute folder that comes from the command line: files in the
  folder of the netlist lose this folder, files in a `--library` folder keep its last part only.
- R2: Any other path below the home folder starts with `~`.
- R3: Standard error, JSON and JUnit reports are unchanged.

## Edge cases and errors

- Netlist given as a relative path, or in the current folder: page as today.
- `.include` in a subfolder: `sub/file.inc` stays.

## Affected areas

- `crates/lohuwika-cli/src/html_report.rs`, `docs/api/report.md`

## Out of scope

- The text of the netlist on the page.

## Decisions and assumptions

- 2026-12-22: found by cleanup 250; a cleanup does not fix bugs.
