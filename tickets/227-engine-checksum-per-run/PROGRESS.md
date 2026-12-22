# 227 - Progress

Updated: 2026-12-22

## State

Faster checksum, tests, docs done.

## Next step

Full test run after the merge of `dev`, then merge.

## Decisions and assumptions

- 2026-12-22: read the whole program on every run, but with a word-wise checksum (4 lanes) instead of
  byte-wise FNV. Nothing stored, so a replaced program can never keep an old checksum.
- 2026-12-22: other checksum text, so entries are misses once (R4, documented in `docs/api/cache.md`).

## Rejected approaches

- Checksum stored by path, size and change time: wrong for a program replaced with the same size
  and time (`cp -p`), and one more file to protect.
- Build-time id: same id for two builds of changed, uncommitted code.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-cli --test cache` | 22 passed |
| `cargo test -p lohuwika-cli --lib cache` | 8 passed |
| best of 15, 40 MB program, loaded machine at 2.1 GHz | old 85.1 ms, new 11.2 ms, of it 6 ms reading |
| median of 15, 46 MB program, idle machine (C1) | old 55.5 ms, new 6.0 ms |

## Test changes

None.

## Open problems

None.
