# 188 - Progress

Updated: 2026-12-21 12:00 UTC

## State

Started. Code read: `library_lines` in `crates/lohuwika-cli/src/cache.rs`, loader in
`lohuwika-libformat` (`LibrarySet`).

## Next step

Tests C1 to C3 in `crates/lohuwika-cli/tests/cache.rs` (fail first), then fix.

## Decisions and assumptions

- 2026-12-21: plan. Keep folder walk of each `--library` folder (R3: key text unchanged for
  runs without dependencies). Add one line per file the loader reads (manifests, part files,
  data files, from `LibrarySet`) outside these folders. Walk does not follow directory links,
  like the loader glob (R2).

## Ideas

## Rejected approaches

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
