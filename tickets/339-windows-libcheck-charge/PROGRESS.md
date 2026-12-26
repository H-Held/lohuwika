# 339 - Progress

Updated: 2026-12-26 UTC

## State

Test fix done (TC-339-1). Windows CI of the branch next (R3: next failing binary).

## Next step

Wait for CI on `windows-latest`; ticket for the next failing binary; full run; merge.

## Decisions and assumptions

- 2026-12-26: R1: the program is right, the tests are wrong. `lohuwika-libcheck` writes `\r\n`
  console line ends on Windows on purpose (`console_bytes` in `src/cli.rs`, like the C++ tool in
  text mode; asserted by `cli.rs::console_output_uses_text_mode_line_ends`). Other test files of
  the crate already turn `\r\n` into `\n` (`cli.rs`, `stimulus_codes.rs`, `toml_errors.rs`);
  `charge.rs` (216) did not.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-libcheck --test charge` (Linux) | 7 passed |
| clippy of `lohuwika-libcheck`, fmt | pass |

## Test changes

TC-339-1: helper `lf` in `tests/charge.rs` (docs/TEST_CHANGES.md, board).

## Open problems

- Windows not run locally; only CI checks it.
