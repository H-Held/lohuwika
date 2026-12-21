# 189 - Progress

Updated: 2026-12-21 07:55 UTC

## State

Fix and docs done. C1 test failed before fix (mode 644), passes after. Next: merge `dev`, full fast run, fmt, clippy, merge.

## Next step

Merge `origin/dev`, full fast run, fmt, clippy, archive, merge.

## Decisions and assumptions

- 2026-12-21: temp entry file created with mode 600 (`OpenOptions::mode`, `create_new`);
  rename keeps the mode. No `chmod` of an existing folder (rd.md edge case).
- 2026-12-21: Windows: no code. Files inherit the folder ACL by default; documented (R2).

## Rejected approaches

- `set_permissions` after create: short window with umask rights.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --test cache`, before fix (test commit `7844cae`) | `test result: FAILED. 12 passed; 2 failed` (mode 420 = 0o644) |
| same, after fix | `test result: ok. 14 passed; 0 failed; 0 ignored` |

## Test changes

None.

## Open problems

None.
