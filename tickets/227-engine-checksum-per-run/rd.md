# 227 - Program checksum: 40 MB hashed on every run that builds a key

- Status: in-progress
- Difficulty: medium (performance, measure first)
- Task: none
- Requested by: ticket 191 (found while measuring)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/227-engine-checksum-per-run
- Merge into: dev
- Needs: none
- Related: 166, 191
- Decision: none
- Version impact: Z

## Goal

Building a cache or reuse key should not hash the whole program every time.

## Findings

- 2026-12-21, ticket 191: `engine()` in `crates/lohuwika-cli/src/cache.rs` hashes the
  40 MB binary on every run that builds a key, also `--format bin` without `--cache`.
  0.067 s per run; after 191 a cache miss costs almost only this.

## Requirements

- R1: Measure first: time of `engine()` per run, before and after.
- R2: A key still changes when the program changes (other build, same version).
- R3: Cost of the program part of the key below 10 ms per run after the first run of a
  given binary, median of 5, release build. If not reachable, record why.
- R4: Same key text as `dev` for the same binary, or a documented one-time miss.

## Edge cases and errors

- Binary replaced while a stored checksum exists (same path, other content): new checksum,
  never the old one.
- Program file not readable: same behaviour as `dev`.

## Affected areas

- `crates/lohuwika-cli/src/cache.rs` (`engine()`), `docs/api/cache.md`.

## Out of scope

- Other parts of the key.

## Decisions and assumptions

- none. Options to weigh: build-time id embedded in the binary; checksum stored next to
  cache entries keyed by path, size and change time.
