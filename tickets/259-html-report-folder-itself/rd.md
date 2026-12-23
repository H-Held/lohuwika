# 259 - HTML report shows a folder named in a message itself

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: cleanup 254
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/259-html-report-folder-itself
- Merge into: dev
- Needs: none
- Related: 251, 254
- Decision: none
- Version impact: Z

## Goal

Ticket 251 shortens files below the folders of the command line. A message about the folder itself, for example `--library` without `library.toml` (E0207), still shows the whole path.

## Requirements

- R1: 251 R1 and R2 also hold for a path that is exactly such a folder.

## Affected areas

- `crates/lohuwika-cli/src/html_report.rs`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 254; a cleanup does not fix bugs.
