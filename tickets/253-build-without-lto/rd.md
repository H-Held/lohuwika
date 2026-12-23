# 253 - Release build without link time optimization

- Status: in-progress
- Difficulty: easy (one build setting, measured)
- Task: none
- Requested by: dennisclaude1 (CI runs stopped by the time limit)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/253-build-without-lto
- Merge into: dev
- Needs: none
- Related: 215
- Decision: none
- Version impact: Z

## Goal

CI ends in time again. The Windows job is stopped after 60 minutes; the runs of 2026-12-22 took 45
to 60 minutes. `lto = "fat"` links each of the more than 80 test programs with all crates again.

## Requirements

- R1: `[profile.release]` uses `lto = "off"`.
- R2: The program is not slower: median of the long suite50 netlists within 3 %.
- R3: Output byte-identical.

## Edge cases and errors

- A build with `CARGO_PROFILE_RELEASE_LTO=fat` still works and gives the same bytes.

## Affected areas

- `Cargo.toml`: profile.

## Out of scope

- The time limit of the CI job (`.github/` is protected).

## Decisions and assumptions

- 2026-12-23: `thin` is no way out: 4 test programs take 117 s, `fat` 105 s, `off` 2 s.
