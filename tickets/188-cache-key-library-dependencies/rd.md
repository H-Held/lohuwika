# 188 - Cache key misses part library dependencies outside the `--library` folder

- Status: in-progress
- Difficulty: medium (key from the files the library loader reads)
- Task: none
- Requested by: cleanup 184 (review)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/188-cache-key-library-dependencies
- Merge into: dev
- Needs: none
- Related: 166, 184
- Decision: none
- Version impact: Z

## Goal

A cache hit must never return a result computed with other part data. Parts from a library
dependency (`[[dependencies]] path = ...` in `library.toml`) outside the `--library` folder
are not in the key.

## Findings

- 2026-12-18, cleanup 184 (review, reproduction described, not repeated): `library_lines` in
  `crates/lohuwika-cli/src/cache.rs` hashes only the files below each `--library` folder. A
  valid library may name a dependency outside it (see
  `library/tests/valid/manifest_dependencies/app`). Changing a part value in the dependency
  gives a cache hit with the old result.
- Same function: `p.is_dir()` follows symbolic links; a link to a parent folder recurses until
  the stack overflows (only when a key is built).

## Requirements

- R1: Every file the part library loader reads goes into the key (by checksum), also from
  dependencies.
- R2: A symbolic link loop in a library folder does not crash; the key is still built or the
  run ends with an error naming the folder.
- R3: Key text of runs without dependencies unchanged where possible; if the key text changes,
  old entries count as misses (no wrong hit).

## Edge cases and errors

- Dependency missing: the error of the library loader, as without `--cache`.
- Same dependency reached twice: counted once.

## Affected areas

- `crates/lohuwika-cli/src/cache.rs` (`library_lines`), maybe a list of read files from `PartLibrary::load`; `crates/lohuwika-cli/tests/cache.rs`; `docs/api/cache.md`.

## Out of scope

- Library format, `lohuwika-libcheck`.

## Decisions and assumptions

- none
