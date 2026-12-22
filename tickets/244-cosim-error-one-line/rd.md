# 244 - Bug: E1028 text has two lines on German Windows

- Status: in-progress
- Difficulty: easy (one place where the system text enters the message)
- Task: none
- Requested by: Henry
- Locked by: H-Held
- Base: dev
- Branch: ticket/244-cosim-error-one-line
- Merge into: dev
- Needs: none
- Related: 147, 168 (test of the lost connection)
- Decision: none
- Version impact: Z

## Goal

Error messages of the co-simulation are one line in every system language. The
full test suite passes on German Windows.

## Findings

- 2026-12-21, German Windows 11: `close_without_bye_is_a_lost_connection`
  (`crates/lohuwika-cli/tests/cosim.rs`) fails in 40 of 40 runs, also on `dev`
  without other changes. CI (English Windows) is green.
- Text: `... connection lost: Eine bestehende Verbindung wurde softwaregesteuert`,
  line break, `durch den Hostcomputer abgebrochen. (os error 10053)`. Windows puts
  the break into its own text; `session.rs` prints it unchanged.

## Requirements

- R1: The system text in cosim errors is one line: every run of line breaks and
  spaces becomes one space. Text and error number stay complete.
- R2: The test stays as strict as it is (one line, no other text).

## Edge cases and errors

- Text without line break: unchanged, byte for byte.

## Affected areas

- `crates/lohuwika-cosim/src/session.rs`, `transport.rs` and other places there that
  print an `io::Error`; `CHANGELOG.md`.

## Out of scope

- System texts of other crates. Translation of messages.

## Decisions and assumptions

- 2026-12-22: fix the message, not the test: a tool that reads one error per line
  breaks on the second line.
