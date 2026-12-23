# 288 - `lohuwika-libcheck`: report a curve file without `# Source:` line

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/288-libcheck-curve-without-source
- Merge into: dev
- Needs: none
- Related: 016
- Decision: none
- Version impact: Z

## Goal

`library/SPEC.md` shows curve files with a `# Source:` line. `lohuwika-libcheck` says nothing when it is missing (check C2
of 016). The origin of data matters: no copied data sheet curves are allowed.

## Requirements

- R1: `lohuwika-libcheck` gives a warning with an own code, the file and the line for a curve file of a part without `# Source: <text>` in its comment lines. Exit code as for other warnings.
- R2: `library/SPEC.md` names the rule. Every shipped curve file follows it.

## Edge cases and errors

- Empty text behind `# Source:` counts as missing.
- A curve file used by several curves or parts is reported once.
- Windows line ends.

## Affected areas

- `crates/lohuwika-libformat/`, `crates/lohuwika-libcheck/`, `library/SPEC.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by 016. A warning, not an error: libraries of users that load today must still load.
