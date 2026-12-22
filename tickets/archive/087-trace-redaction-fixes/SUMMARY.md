# 087 - Summary

- Result: `Authorization` values are redacted in any case; the home path is replaced everywhere except inside a longer path. Code: `crates/lohuwika-trace/src/redact.rs`.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `2cddd73`, `tickets/087-trace-redaction-fixes/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | same rule for the character after the home path: any character that cannot continue a name ends it | `/home/al` before a line break or tab was not shortened |
| 2026-12-22 | `-I`, `-L` are flags only at the start or after a character that ends a path | `/x-I/home/al` stays |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-trace` | 12, 2, 2, 7, 15, 1 passed; 0 failed |
| new tests with the old functions | all 3 fail |
| CI on `2cddd73` (full run: Linux, Windows, cargo deny) | pass |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests of `field.rs`, which CI runs) | 1871 passed 0 failed 16 ignored |

eval.md: C1 to C7 pass.

## Test changes

None. New tests only.

## Not verified, open points

None.
