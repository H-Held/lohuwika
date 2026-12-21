# 189 - Progress

Updated: 2026-12-21 09:15 UTC

## State

Code, tests and docs done; `origin/dev` merged (no change). Merge into `dev` blocked: 4
required fast tests (`crates/lohuwika-layout/tests/field.rs`, viewer checks) need a
Chromium-family headless browser; this machine has only Firefox, no Chromium, no root to
install one. They fail with `no headless browser: install Chromium, Chrome or Edge, or set
LOHUWIKA_TEST_BROWSER` (by design, no skip, 046). Unrelated to 189 (layout crate not
touched). WORKFLOW: a required test cannot run, no merge.

## Next step

Run `cargo test --release --locked -p lohuwika-layout --test field` with a Chromium browser
(`LOHUWIKA_TEST_BROWSER`), then SUMMARY, archive, board, INDEX, CHANGELOG
(`### Fixed`), merge `--no-ff` into `dev`. Draft SUMMARY: see Tests and Decisions here.

## Decisions and assumptions

- 2026-12-21: temp entry file created with mode 600 (`OpenOptions::mode`, `create_new`);
  rename keeps the mode. No `chmod` of an existing folder (rd.md edge case).
- 2026-12-21: Windows: no code. Files inherit the folder ACL by default; documented (R2).

- 2026-12-21: tests start the binary via `sh -c "umask 022; exec ..."`: umask of the test
  process is unknown (CI may use 077, then the test would pass without the fix).
- 2026-12-21: `docs/TASKS.md` stays unchanged at merge: `Task: none` (as 206).

## Rejected approaches

- `set_permissions` after create: short window with umask rights.
- Umask set in the test process: needs `libc`/`unsafe`, affects parallel tests.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --test cache`, before fix (test commit `7844cae`) | `test result: FAILED. 12 passed; 2 failed` (mode 420 = 0o644) |
| same, after fix | `test result: ok. 14 passed; 0 failed; 0 ignored` |
| `cargo test --workspace --release --locked --no-fail-fast -- --skip speed_medium --skip speed_slow` (after merge of `origin/dev` `787012a`) | sum of all `test result` lines: 1726 passed, 4 failed, 5 ignored; the 4 = `field.rs` c1, c4, c5, c6, no headless browser |
| `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |

## Test changes

None.

## Open problems

- 4 viewer tests not runnable here (see State).
- Only Linux verified locally. macOS (same unix code) only by CI. Windows ACL behaviour not
  verified: no Windows machine, no Windows test.
