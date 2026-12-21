# 188 - Progress

Updated: 2026-12-21 12:35 UTC

## State

Fix done, affected tests pass. `dependency_lines` in `crates/lohuwika-cli/src/cache.rs`
loads the libraries with `LibrarySet` and adds every read file outside the `--library`
folders. `library_lines` skips directory links. docs/api/cache.md, CHANGELOG updated.

## Next step

Full fast run running (build slow, shared machine). Then eval, merge.

## Decisions and assumptions

- 2026-12-21: plan. Keep folder walk of each `--library` folder (R3: key text unchanged for
  runs without dependencies). Add one line per file the loader reads (manifests, part files,
  data files, from `LibrarySet`) outside these folders. Walk does not follow directory links,
  like the loader glob (R2).

- 2026-12-21: no `KEY_FORMAT` bump. Old entries with dependencies or directory links get
  another key text: miss, never a wrong hit (R3). Engine checksum changes per build anyway.
- 2026-12-21: missing dependency: key ignores it, run ends with the loader error E0121 (same
  text as without `--cache`).

## Ideas

## Rejected approaches

- File list from `PartLibrary::load` (lohuwika-spice API change): more code; `LibrarySet`
  already exposes manifests, part paths and data files.
- Walk whole dependency folders: misses part files listed with `../` paths; adds unread files.
- Follow directory links with a visited set: a link to a parent walks the whole parent tree.

## Tests

| Command | Result (summary line) |
|---|---|
| before fix: `cargo test --release --locked --test cache -- library_dependency link_loop` | `changed_part_of_a_library_dependency_is_a_miss` FAILED (`cache: hit`); `link_loop_in_a_library_folder_builds_the_key` FAILED (`runs end within 60 s: Timeout`) |
| `cargo test --release --locked --test cache --test library_parts` (cli) | `17 passed; 0 failed`, `38 passed; 0 failed` |
| `cargo test --release --locked --lib cache::` (cli) | `5 passed; 0 failed` |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | ok |

## Test changes

None.

## Open problems
