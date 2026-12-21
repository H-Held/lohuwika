# 188 - Summary

- Result: done. Cache key holds every file the part library loader reads outside the
  `--library` folders: manifests, part files and data files of `[[dependencies]]`, by
  checksum, each file once by real path (R1). Key walk of the `--library` folders does not
  follow directory links, like the loader globs: no loop, no hang (R2). Runs without such
  files keep their key text; affected old entries are misses once (R3).
- Code: `dependency_lines`, `library_lines` in `crates/lohuwika-cli/src/cache.rs`. Docs:
  `docs/api/cache.md` "What decides a hit".
- Merged into: `dev`
- Version impact: Z
- Last complete progress: commit `67f7012`.
- Base commit: `62f3aed`; `dev` merged in at `8775114` (only tickets/decisions: 201).

## Decisions

- Dennis, 2026-12-21: merge without the 4 `field.rs` browser tests, as 135. No headless
  browser on this machine; CI has Chrome.
- 2026-12-21: file list from `LibrarySet` (lohuwika-libformat, public fields), loaded a
  second time only when a key is built. No API change in lohuwika-spice.
- 2026-12-21: keep the full walk of each `--library` folder, add only files outside it
  (R3: unchanged key text without dependencies).
- 2026-12-21: no `KEY_FORMAT` bump: changed key text is a miss, never a wrong hit; engine
  checksum changes per build anyway. Not a breaking change of a file format.
- 2026-12-21: C3 behaviour = key built (rd.md allows key or error). On Linux one link to a
  parent ended by `ELOOP` after 40 levels (no crash, 40 copies in the key); two links made
  2^40 paths, a hang. Test uses two links.
- 2026-12-21: missing dependency: key ignores it; run ends with the loader error E0121, same
  text as without `--cache`.
- 2026-12-21: shown path of a dependency file: loader path, lexically normalized, `/`.
- 2026-12-21: `docs/TASKS.md` unchanged: `Task: none`.

## Rejected approaches

- File list from `PartLibrary::load`: API change in lohuwika-spice for the same data.
- Walk whole dependency folders: misses part files listed as `../x.toml`; adds unread files.
- Follow directory links with a visited set: a link to a parent walks the whole parent tree.

## eval.md checks

| # | Result |
|---|---|
| C1 | pass: `changed_part_of_a_library_dependency_is_a_miss`: `cache: miss, changed: <tmp>/lib/base/parts/generic_cache_load.toml <16 hex>`, new values = run without cache |
| C2 | pass: same test, unchanged second run is a hit with the same output |
| C3 | pass: `link_loop_in_a_library_folder_builds_the_key` (`cfg(unix)`): two links `..`, stored, then hit, within 60 s |

## Tests

New: in `crates/lohuwika-cli/tests/cache.rs` C1/C2 (negative+positive), C3 (negative,
timeout 60 s), `missing_library_dependency_is_the_loader_error` (negative: exact E0121
text, same with and without `--cache`, no entry); unit test
`dependency_files_are_in_the_key_once` in `cache.rs` (one line for a shared dependency,
none without).

Before fix: C1 test FAILED (`cache: hit`), C3 test FAILED (`runs end within 60 s: Timeout`).

| Command | Result |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --test cache --test library_parts` | `17 passed; 0 failed`, `38 passed; 0 failed` |
| `cargo test --workspace --release --locked --no-fail-fast -- --skip speed_medium --skip speed_slow` | sum of `test result` lines: 1734 passed, 4 failed, 5 ignored; the 4 = `lohuwika-layout --test field` c1, c4, c5, c6: `no headless browser` (see Decisions) |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |

## Test changes

None. 4 tests added.

## Open points

- `lohuwika-layout --test field` (4 viewer tests) only in CI.
- Only Linux verified. Windows (path display, no symlink test) and macOS only by CI.
- Key costs one more library load per cached run with `--library`; not measured (no
  performance claim).
