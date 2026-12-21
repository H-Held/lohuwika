# 210 - Mutation test baseline (cargo-mutants) - Eval

## Setup

```sh
cargo install --locked cargo-mutants@<version pinned in scripts/mutants.sh>
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `scripts/mutants.sh lohuwika-math` | exit 0, line `mutants: lohuwika-math: caught N, missed N, unviable N, timeout N`, `target/mutants/lohuwika-math/outcomes.json` exists |
| C2 | R1 | negative | in temp copy delete all asserts of `crates/lohuwika-math/tests/special.rs`, run C1 again | `missed` count higher than in C1 |
| C3 | R2 | positive | C1 on clean tree | no line `baseline tests fail` |
| C4 | R2 | negative | temp copy: add `#[test] fn x(){panic!()}` to a math test, run `scripts/mutants.sh lohuwika-math` | exit 1, `mutants: baseline tests fail for lohuwika-math`, no new `outcomes.json` |
| C5 | R1 | negative | `scripts/mutants.sh no-such-crate` | exit 2, `mutants: unknown crate no-such-crate` |
| C6 | R3 | positive | open `docs/MUTATION_BASELINE.md` | date, commit, version, row for every workspace crate, missed list for the 4 core crates |
| C7 | R3 | negative | count workspace members in `Cargo.toml` vs table rows | equal; a crate missing in the table fails the check |
| C8 | R4 | positive | `python scripts/mutants-compare.py a.json b.json` with outcomes of C1 and C2 | exit 0, "only A" ≥ 1, counts add up to caught of A ∪ B |
| C9 | R4 | negative | `python scripts/mutants-compare.py missing.json b.json` | exit 2, `mutants-compare: cannot read missing.json` |
| C10 | R5 | positive | read `.github/workflows/mutants.yml` | nightly cron with the 4 core crates, weekly cron with all others, `workflow_dispatch`, artifact upload |
| C11 | R5 | negative | same file | no `continue-on-error` on the R2 step; missed count not used as exit code |
| C12 | R6 | positive | `docs/TESTING.md` | section "Mutation tests" with commands and replace rule |
| C13 | R6 | negative | link check of `docs/` (existing doc test) | passes; temp copy with broken link to `MUTATION_BASELINE.md` fails |
| C14 | R1 | positive | log of C1 | cargo-mutants ran the tests of the whole workspace |
| C15 | R5 | negative | dispatch run of the core crates | no job ends by the CI time limit; shard counts add up to the mutant total |

## Required tests

- All fast tests. `cargo test -p lohuwika-cli --test docs_commands`.

## Done when

- All checks pass, baseline committed, no test or engine file changed.
