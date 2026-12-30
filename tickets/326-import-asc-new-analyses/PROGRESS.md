# 326 - Progress

Updated: 2026-12-29 23:00 UTC

## State

Code, tests and docs are done; all checks of `eval.md` pass. `origin/dev` of 2026-12-28 is merged.

- 2026-12-29: everything is committed and pushed. CI run 52628608114: Linux and `cargo deny` green. Windows: only the 5 tests of `lohuwika-mcp --test mcp_http` fail, as on `dev` (LoHuWiKa#342). Cargo stops there, so the crates after `lohuwika-mcp` did not run on Windows.

## Next step

Merge `dev`, full test run (all time classes), `SUMMARY.md`, merge into `dev`. Waits for LoHuWiKa#342: until then Windows CI is red.

## Decisions and assumptions

- 2026-12-28: `.pz` in the form of SPICE stays a line too: 067 is in `dev` now.
- 2026-12-28: `.noise ... list` stays a comment: LTspice has this form, `lohuwika run` does not.
- 2026-12-28: in a sheet with only `.noise` or `.pz`, every `.meas` line is a comment: `run` refuses `.meas` next to them. With `.tran`, `.dc` or `.ac` in the sheet the lines stay as in 303.
- 2026-12-28: `.loop` and `.stim` stay lines: `run` knows them: the same rule as for `.check` and `.tol`.
- 2026-12-28: the reason of a comment stays `not supported by lohuwika: <line>`: 303 has tests for this exact text.
- 2026-12-28: `.temp` stays a comment: 218 is not in `dev` yet. `run` has `.temp` only with `.noise`, and not for the operating point as LTspice.

## Rejected approaches

None.

## Tests

All after the merge of `origin/dev`.

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-spice -p lohuwika-cli`, fast tests and doc tests | 2144 passed; 0 failed |
| `--test import_asc -- t326` with the old `directive.rs` and `mod.rs` | 3 of 3 fail: `.noise` (C1), lines next to it (C2), `.pz` |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |

## Test changes

None, only new tests.

## Open problems

- After 218: `.temp` can stay a line when `run` uses it for the operating point too. Then the text in `import-asc.md` and test `t326_c2_unsupported_lines_next_to_noise` change.
- `.step param` next to `.noise` or `.pz` stays a line; `run` refuses the pair with its own message.
- Not run here: the full run, `speed_medium`, `speed_slow`, `cargo deny check`, Windows.
