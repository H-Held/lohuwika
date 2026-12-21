# 189 - Cache entries readable only by the user

- Status: in-progress
- Difficulty: easy (file mode, Windows check)
- Task: none
- Requested by: cleanup 184 (review)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/189-cache-entries-private
- Merge into: dev
- Needs: none
- Related: 166, 184
- Decision: none
- Version impact: Z

## Goal

Cache entries hold the netlist (the key). 166 planned them as readable by the user only;
only a folder LoHuWiKa creates gets mode 700. Entry files get the umask (often 644), an
existing folder keeps its mode, Windows has no handling.

## Findings

- 2026-12-18, cleanup 184, read on `3472733`: `create_private_dir` (`cache.rs`) sets 0700
  only on new folders under `cfg(unix)`; entries are created with default rights.
  `docs/api/cache.md` was corrected in 184 to say what the code does.

## Requirements

- R1: New cache entry files have mode 600 on Linux and macOS.
- R2: Windows: entries inherit the ACL of the user's profile folder (default
  `%LOCALAPPDATA%`); document it. Other folders: documented as the user's choice.
- R3: `docs/api/cache.md` states R1 and R2.

## Edge cases and errors

- Existing folder with wider rights (`LOHUWIKA_CACHE_DIR`): rights unchanged, entries still 600.
- Existing entries from 166: unchanged until replaced.

## Affected areas

- `crates/lohuwika-cli/src/cache.rs` (temporary entry file), `docs/api/cache.md`, tests.

## Out of scope

- Cache format, key.

## Decisions and assumptions

- none
