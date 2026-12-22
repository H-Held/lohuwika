# 214 - Independent cross-check of the 4 golden cases of TC-137-1 - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | read README | all 4 cases with method and reason |
| C2 | R1 | negative | same | no fifth case, no case without method |
| C3 | R2 | positive | `cargo test -p lohuwika-core --release --test golden_crosscheck analytic` | pass (or R5 path documented) |
| C4 | R2, R6 | negative | `... crosscheck_detects_wrong_value` | value × 1.001 rejected with `CROSSCHECK:` line |
| C5 | R3 | positive | README of an ngspice case | command, ngspice version, CSV present |
| C6 | R3 | negative | `grep -r ngspice .github/` | no CI step needs ngspice |
| C7 | R4 | positive | `... --test golden_crosscheck` | all non-ignored cases pass, ≤ 2 s each |
| C8 | R4 | negative | `git diff origin/dev -- engine-golden/cases crates/lohuwika-core/src` | empty |
| C9 | R5 | positive | if a case mismatches: `ls decisions/open/` | file with numbers, test ignored with its name, TEST_CHANGES row |
| C10 | R5 | negative | same case | tolerance in README not raised |

## Required tests

- All fast tests. `cargo test -p lohuwika-core --release --test golden`.

## Done when

- All checks pass.
