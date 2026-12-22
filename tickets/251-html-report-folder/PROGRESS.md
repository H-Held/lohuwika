# 251 - Progress

Updated: 2026-12-22 18:10 UTC

## State

Fix, test and docs are complete. The branch contains 177, so it merges after 177.

## Next step

Full test run after the merge of `dev`, then merge.

## Decisions and assumptions

- 2026-12-22: own function in `html_report.rs` instead of `Redactor` of `lohuwika-trace`: that one knows
  only the home folder and removes texts that look like secrets.
- 2026-12-22: other absolute paths, for example `/srv/x.lib`, stay on the page, as the ticket asks.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-cli --test html_report`, before the fix | 13 passed; 1 failed |
| same, after the fix | 14 passed; 0 failed |

## Test changes

None.

## Open problems

None.
