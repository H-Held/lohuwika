# 320 - Summary

- Result: an image of `lohuwika mech modal --png-dir` never replaces the board, the config or the file of `--json`: usage error,
  exit 2, nothing written. Docs: [mech.md](../../../docs/api/mech.md#exit-codes-and-errors).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/320-mech-modal-overwrites/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | all images `mode_01.png` to `mode_<modes>.png` are outputs in the existing check of LoHuWiKa#271 | one rule and one text for all commands |
| 2026-12-23 | that check now also knows files in a folder that is not there yet | `--json p/mode_01.png --png-dir p` makes `p`. Other commands gain it too: a call that failed with "cannot write" can be a usage error now |
| 2026-12-23 | two images that are hard links to one file are refused | one image would replace the other |
| 2026-12-23 | `image_name` is public in `lohuwika_layout::mech` | the check and the writer use one name |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test mech_cli`, old code | 10 passed; 2 failed: the two new tests. Both commands of the report ended with exit 0 |
| `cargo test --release -p lohuwika-cli --lib --test mech_cli --test outputs --test fit --test test_pairs --test docs_commands`, fast tests | 185 passed; 0 failed |
| `cargo test --release -p lohuwika-layout --test mech`, fast tests | 20 passed; 0 failed |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| full local run | 3463 passed 0 failed 17 ignored (batch of 317 318 319 320 321) |

## Test changes

None.

## Not verified, open points

- `layout --png-dir` has the same gap. It is out of scope; `docs/api/transient.md` lists it as not found.
- Windows: two new files whose names differ only in case are not seen, as before. Not run on Windows or macOS.
