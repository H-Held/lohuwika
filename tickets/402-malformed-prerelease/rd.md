# 402 - Versions of libraries: malformed prereleases are accepted

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bugs get their own ticket)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/402-malformed-prerelease
- Merge into: dev
- Needs: none
- Related: LoHuWiKa#394, #399
- Decision: none
- Version impact: Z

## Goal

The form of a version follows SemVer 2.0.0 section 9: no empty identifiers and no leading zeros in numbers of a prerelease. Today `parse_semver` accepts
`1.0.0-rc.01`, `1.0.0-rc..1` and `1.0.0-.`; `=1.0.0-rc.1` accepts `rc.01`.

## Requirements

- R1: `parse_semver` refuses empty identifiers and numbers with leading zeros in a prerelease; a manifest with such a version gives E0014.
- R2: `library/SPEC.md` says it.

## Edge cases and errors

- `0` alone is a valid number; `0a` is text and valid.

## Affected areas

- `crates/lohuwika-libformat/src/util.rs`, `library/SPEC.md`, `library/invalid/`.

## Out of scope

- Build metadata (`+...`).

## Decisions and assumptions

- 2026-12-31: found by cleanup 399 by reading, not by a run.
- 2026-12-31: a library with such a version is refused from then on; none is in `library/` (assumed, check it).
