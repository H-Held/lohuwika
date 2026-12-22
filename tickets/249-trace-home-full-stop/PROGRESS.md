# 249 - Progress

Updated: 2026-12-22 UTC

## State

- Fixed in `shorten_home`: full stops after the home path belong to a name only if the name goes on.
- C1 to C4 pass. C1 fails before the fix.

## Next step

Merge `dev` after 248, full run, merge.

## Decisions and assumptions

- 2026-12-22: `/home/al.-` stays: `-` can be part of a file name.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-trace` | all pass (13 unit tests) |
| `cargo test --release -p lohuwika-cli --test trace_cli` | `19 passed; 0 failed` |
| `HOME=/home/alx lohuwika --trace <dir> run /home/alx.` | trace: `["run","~."]`, no `/home/alx` |

## Test changes

None: one new test.

## Open problems

None.
