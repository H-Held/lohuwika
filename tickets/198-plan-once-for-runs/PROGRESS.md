# 198 - Progress

- State: code, tests and docs done. Open: speed measurement on an idle machine, suite50 `same`.
- Tests: `cargo test --release -p lohuwika-cli --lib --test reuse_plan --test step --test tolerance`:
  84, 3, 12, 11 passed; 0 failed. `--mc 40` of the 25 short suite50 netlists with 1 and 5 jobs: 50 of
  50 byte-identical to the base.
- Decision: the pivot order depends on the values. Each run computes its order; the plan is used
  again only for the same order. Else the last digits could change (R2).
- Finding: import and plan are 10 to 50 % of a short run. A factor of 1.3 is not possible for
  most of the netlists.
