# 213 - Protect test oracle folders - Eval

## Setup

None.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `grep -n "tests/oracle" docs/WORKFLOW.md` | line in section "Protected files" with `crates/*/tests/oracle/**` and `engine-golden/**` |
| C2 | R1 | negative | same section | `crates/*/tests/*.rs` not listed |
| C3 | R2 | positive | `cat .github/CODEOWNERS` | both paths with owner `@H-Held` |
| C4 | R2 | negative | same | no line for `crates/*/tests/*.rs` |
| C5 | R3 | positive | `docs/TESTING.md` | rule present |
| C6 | R3 | negative | doc link test with broken link in temp copy | fails |
| C7 | R4 | positive | `git log -1 --format=%B` of the change | trailer `Decision: Henry, 2026-12-21` |
| C8 | R4 | negative | same | no change to other protected files in the commit |

## Required tests

- All fast tests.

## Done when

- All checks pass.
