# 320 - Progress

Updated: 2026-12-23 12:14 UTC

## State

Code, tests and docs are done. Not committed.

## Next step

Review, full local run, commit.

## Decisions and assumptions

- 2026-12-23: all images `mode_01.png` to `mode_<modes>.png` are outputs in the existing check of LoHuWiKa#271. Why: one rule and one text for all commands.
- 2026-12-23: that check now also knows files in a folder that is not there yet. Why: `--json p/mode_01.png --png-dir p` makes `p`. Other commands gain it too: a call that failed with "cannot write" can be a usage error now.
- 2026-12-23: two images that are hard links to one file are refused. Why: one image would replace the other.
- 2026-12-23: `image_name` is public in `lohuwika_layout::mech`. Why: the check and the writer use one name.

## Ideas

None.

## Rejected approaches

- Check only in `mech_cmd.rs`: links and `new/..` need the same rules as the other commands.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test mech_cli`, old code | 10 passed; 2 failed: the two new tests. Both commands of the report ended with exit 0 |
| `cargo test --release -p lohuwika-cli --lib --test mech_cli --test outputs --test fit --test test_pairs --test docs_commands`, fast tests | 185 passed; 0 failed |
| `cargo test --release -p lohuwika-layout --test mech`, fast tests | 20 passed; 0 failed |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` | clean |

## Test changes

None.

## Open problems

- `layout --png-dir` has the same gap. It is out of scope; `docs/api/transient.md` lists it as not found.
- Windows: two new files whose names differ only in case are not seen, as before. Not run on Windows or macOS.
