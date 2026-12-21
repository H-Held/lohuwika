# 215 - Nightly reference jobs and CI check for silent skips

- Status: in-progress
- Difficulty: medium (CI, C++ reference build, output check)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/215-nightly-reference
- Merge into: dev
- Needs: none
- Related: 121 (TC-121-1, TC-121-2), studio#032, 210
- Decision: Henry, 2026-12-21 (`.github/` change, test rebuild plan 7.4)
- Version impact: none

## Goal

Some independent checks never or rarely run: the differential tests against
the C++ engine (never) and the KiCad DRC test (only on changes in
`lohuwika-route`). Read-only tests of TC-121 skip silently as root. Run the
first nightly. Make a skip in CI visible as failure.

## Requirements

- R1: `.github/workflows/nightly.yml`, schedule nightly + `workflow_dispatch`:
  builds C++ `lohuwika` and C++ `lohuwika-libcheck` from commit `759ab38` (see
  `engine-golden/README.md`), cached by commit, runs
  `cargo test -p lohuwika-cli --release --test differential -- --ignored` and
  `cargo test -p lohuwika-libcheck --release --test differential -- --ignored`
  with `LOHUWIKA_CPP` and `LOHUWIKA_LIBCHECK_CPP`.
  Inputs are limited to what `759ab38` knows: netlists and library files without
  newer directives, parts or format keys, listed in a committed file next to
  each test. A netlist with an intended result change is left out with its
  reason. Run both locally before the workflow is written.
- R2: Same workflow runs `kicad_drc` with `-- --ignored` like
  `kicad-drc.yml`, without path filter.
- R3: Linux job of `rust.yml` runs the tests of TC-121 (`mech_cli`,
  `trace_log`) with `--show-output` and fails with
  `silent skip in CI: <test>` if output has `skipped: folder writable (root?)`.
- R4: `docs/TESTING.md`: nightly jobs, what they need, skip rule.

## Edge cases and errors

- C++ build fails: job fails, no silent pass.
- Env var missing: tests stay ignored in normal `rust.yml` as today.

## Affected areas

- `.github/workflows/nightly.yml` (new), `.github/workflows/rust.yml`, `docs/TESTING.md`
- `crates/lohuwika-cli/tests/differential.rs`, `crates/lohuwika-libcheck/tests/differential.rs` (inputs)

## Out of scope

- No test change except the input lists of the two differential tests. No
  comparison rule changes. TC-121 skips stay for local root runs.
- studio (own ticket studio#032).

## Decisions and assumptions

- 2026-12-21: skip rule "CI fails on skip line" (Henry).
- 2026-12-21: C++ reference commit `759ab38` as named in `engine-golden/README.md`.
- 2026-12-21: input lists instead of every `.cir`: the C++ engine cannot know newer features. This is a test change of this ticket; record it under "Test changes".
