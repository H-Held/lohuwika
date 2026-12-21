# 213 - Summary

## Result

Test oracle folders are protected files. `crates/*/tests/oracle/**` and `engine-golden/**` in
`docs/WORKFLOW.md` "Protected files" and in new `.github/CODEOWNERS` (owner `@H-Held`). Rule in
`docs/TESTING.md` "Oracle data": oracle data only there, test code reads it, no limit literal in test code.
Test code (`crates/*/tests/*.rs`) stays unprotected.

## Decisions

- 2026-12-21: CODEOWNERS paths `/crates/*/tests/oracle/`, `/engine-golden/`. GitHub syntax: trailing `/`
  covers everything below, `*` one folder level.
- 2026-12-21: C1 to C6 as test `crates/lohuwika-cli/tests/oracle_protection.rs`, so the rule cannot vanish
  unnoticed. C7, C8 by hand on commit `6a65456`: trailer `Decision: Henry, 2026-12-21`; it changes only
  `docs/WORKFLOW.md`, `.github/CODEOWNERS` (both named by the ticket) and `docs/TESTING.md`.
- 2026-12-21: emu, studio, eda not changed. Oracle paths exist only in LoHuWiKa; rd.md names only LoHuWiKa
  files. Their `docs/WORKFLOW.md` copies lack this paragraph until the next rule sync.
- 2026-12-21: no CHANGELOG entry: version impact none, rules only (as 190).
- 2026-12-21: merged without the 4 `lohuwika-layout --test field` browser tests (c1, c4, c5, c6,
  `no headless browser`, no Chromium here). Dennis, 2026-12-21, as 135. CI has Chrome.

## Tests

| Command | Result |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --test oracle_protection` | `test result: ok. 4 passed; 0 failed` |
| `cargo test --workspace --release --locked --no-fail-fast -- --skip speed_medium --skip speed_slow` | 1783 passed, 4 failed (field.rs browser tests), 5 ignored, 147 binaries |
| `cargo fmt --all --check` | pass |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |

Fast run was on `944883c`; after it only `cargo fmt` of the new test (`oracle_protection` passes again)
and a merge of `dev` with ticket files only.

## Test changes

None. New test file only.

## Open points

- Rule sync of `docs/WORKFLOW.md` to emu, studio, eda.
- Not verified: CODEOWNERS on GitHub (no `gh` here); CI.

## Version impact

none

Last complete PROGRESS.md: `f90ed45`.
