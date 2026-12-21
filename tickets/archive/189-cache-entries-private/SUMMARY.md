# 189 - Summary

- Result: done. New cache entries have mode 600 on Linux and macOS, whatever the umask
  (R1). The temporary entry file is created with `OpenOptions::mode(0o600)` and
  `create_new`; the rename keeps the mode. Windows: no own code, entries inherit the ACL
  of the folder; documented (R2). `docs/api/cache.md` states both (R3).
- Code: `create_private_file` in `crates/lohuwika-cli/src/cache.rs`.
- Merged into: `dev`
- Version impact: Z
- Last complete progress: commit `e0bd9d8`.
- Base commit: `787012a`; `dev` merged in at `b181b1e` (with 185, 186, 190).

## Decisions

- Dennis, 2026-12-21: merge without the 4 `field.rs` browser tests, as 135. No Chromium
  on this machine (only Firefox, no root); CI has Chrome.
- 2026-12-21: mode at creation, not `set_permissions` afterwards: no window with umask
  rights.
- 2026-12-21: existing folder (for example `LOHUWIKA_CACHE_DIR` with 755) is not changed:
  rd.md edge case; the folder is the user's.
- 2026-12-21: Windows without code: the default folder under `%LOCALAPPDATA%` is in the
  user's profile; its ACL is inherited by new files. Own ACL code would need a new
  dependency or `unsafe` Win32 calls for no gain in the default case.
- 2026-12-21: tests start the binary through `sh -c "umask 022; exec ..."`: the umask of
  the test process is unknown (CI may have 077, then a test would pass without the fix).
- 2026-12-21: `docs/TASKS.md` unchanged: ticket has `Task: none` (as 206).

## Rejected approaches

- `set_permissions` after create: short window with umask rights.
- Setting the umask in the test process: needs `libc`/`unsafe`, affects parallel tests.

## eval.md checks

| # | Result |
|---|---|
| C1 | pass: `entries_are_readable_by_the_user_only`, umask 022, entry 600, new folder 700 |
| C2 | pass: same test on the `dev` state (test commit `7844cae`, before fix): entry 644 (`left: 420`, `right: 384`) |

## Tests

New in `crates/lohuwika-cli/tests/cache.rs`, both `cfg(unix)`, mode via metadata (holds
as root too):

- positive `entries_are_readable_by_the_user_only` (C1).
- negative `existing_wide_folder_keeps_its_rights_entries_stay_private`: an existing
  folder 755 is not changed (forbidden state change), entry in it still 600, no `.tmp`
  file stays.
- Both failed before the fix (`12 passed; 2 failed`), pass after.

| Command | Result |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --test cache` | `test result: ok. 14 passed; 0 failed; 0 ignored` |
| `cargo test --workspace --release --locked --no-fail-fast -- --skip speed_medium --skip speed_slow` (merged state) | sum of `test result` lines: 1730 passed, 4 failed, 5 ignored; the 4 = `lohuwika-layout --test field` c1, c4, c5, c6: `no headless browser` (see Decisions) |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |

## Test changes

None. 2 tests added.

## Open points

- `lohuwika-layout --test field` (4 viewer tests) not run here, only in CI.
- Only Linux verified locally. macOS (same unix code path) only by CI. Windows ACL
  behaviour not verified: no Windows machine, no Windows test.
- Entries written before 189 keep their rights until replaced (rd.md edge case).
