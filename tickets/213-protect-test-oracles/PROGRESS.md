# 213 - Progress

Updated: 2026-12-21 23:40 UTC

## State

R1 to R3 done. Test `crates/lohuwika-cli/tests/oracle_protection.rs` (C1 to C6). Full fast run next.

## Next step

Fast tests, fmt, clippy; SUMMARY, archive, merge.

## Decisions and assumptions

- 2026-12-21: CODEOWNERS paths `/crates/*/tests/oracle/` and `/engine-golden/`. GitHub syntax: trailing `/` covers
  everything below, `*` one folder level. Same paths as R1.
- 2026-12-21: C1 to C6 as one test file, so the rule cannot vanish unnoticed. C7, C8: checked on the commit by hand.
- 2026-12-21: other repositories (emu, studio, eda) not changed. Oracle paths exist only in LoHuWiKa; rd.md names
  only LoHuWiKa files. WORKFLOW.md copies there differ by this one paragraph until the next rule sync.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --test oracle_protection` | `test result: ok. 4 passed; 0 failed` |

## Test changes

None.

## Open problems

None.
