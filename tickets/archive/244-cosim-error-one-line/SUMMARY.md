# 244 - Summary

- Result: done. System texts in the cosim errors E1020 and E1028 are one line (`io_text` in
  `crates/lohuwika-cosim/src/error.rs`). A text without line break stays unchanged.
- Merged into: `dev`
- Version impact: Z
- Last complete progress: `f559ea7` (no `PROGRESS.md`, one session).

## Tests

| Check | Result |
|---|---|
| C1, C2 | `io_text_puts_a_broken_text_on_one_line`, `io_text_keeps_a_text_without_line_break`: ok |
| C3 | `close_without_bye_is_a_lost_connection`, German Windows 11: 20 of 20 ok; before the fix 40 of 40 failed |
| C4 | `cosim.rs` unchanged; `lost_send_or_receive_takes_only_the_two_texts`: ok |

| Command on `f559ea7` | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast`, German Windows 11 | 1782 passed, 0 failed, 9 ignored |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | ok |
| CI run 50948145673 (Linux, Windows, cargo deny) | green |

## Test changes

Two new unit tests in `error.rs`. No existing test changed.

## Not verified, open points

- None.
