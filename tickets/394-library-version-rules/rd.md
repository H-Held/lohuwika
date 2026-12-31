# 394 - Version rules of libraries: `^0.x` and the order of prereleases

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/394-library-version-rules
- Merge into: dev
- Needs: none
- Related: 392
- Decision: none
- Version impact: none

## Goal

The version rules in the code and in `library/SPEC.md` are the same, and prereleases have the order of SemVer 2.0.0. Two differences in `crates/lohuwika-libformat/src/util.rs`:

1. `version_satisfies`: `^0.2.0` does not accept `0.3.0`, because for major 0 the minor version must be the same too. SPEC section 2 says only: same major version, at least the given version.
2. `compare_semver` compares prereleases as text: `1.0.0-rc.10` is lower than `1.0.0-rc.2`.

## Requirements

- R1: SPEC and code have the same rule for `^` with major 0.
- R2: `compare_semver` follows SemVer 2.0.0 section 11: numeric identifiers compare as numbers and are lower than text, more identifiers are higher when all before are equal, a release is higher than its prerelease.

## Edge cases and errors

- Numeric identifiers with more than 19 digits: right order, no crash.

## Affected areas

- `crates/lohuwika-libformat/src/util.rs`, `library/SPEC.md`.

## Out of scope

- The other comparators and the form of a version (E0014).

## Decisions and assumptions

- 2026-12-31: found by the review of the unit tests of LoHuWiKa#392. Not fixed there, because a fix changes behaviour.
- 2026-12-31: for R1 the SPEC changes, not the code: it is the usual rule for `^` (assumed).
