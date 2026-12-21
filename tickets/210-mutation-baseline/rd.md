# 210 - Mutation test baseline (cargo-mutants)

- Status: in-progress
- Difficulty: medium (new tool, long runs, CI file, report format)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/210-mutation-baseline
- Merge into: dev
- Needs: none
- Related: 003 (test pairs), 211, 212
- Decision: Henry, 2026-12-21 (new file in `.github/`, test rebuild plan 7.1)
- Version impact: none

## Goal

Measure how many real bugs the tests find. `cargo-mutants` puts small bugs in
the code (`<` for `<=`, `+` for `-`, body replaced by default value) and counts
which ones no test catches. Gives a number per crate. Yardstick for the test
rebuild: old tests are replaced only when the new ones catch at least as many
mutants.

## Requirements

- R1: `scripts/mutants.sh <crate>...` runs `cargo mutants` per crate with a
  pinned `cargo-mutants` version, release profile, tests of the whole workspace
  for every mutant (`--test-workspace true`, verify against the pinned version), output in
  `target/mutants/<crate>/`. Prints per crate one line
  `mutants: <crate>: caught N, missed N, unviable N, timeout N`.
- R2: Baseline tests of a crate fail before mutation: script stops with exit
  code 1 and `mutants: baseline tests fail for <crate>`. No report written for
  that crate.
- R3: `docs/MUTATION_BASELINE.md`: date, commit, `cargo-mutants` version,
  table of R1 counts for every workspace crate, and list of missed mutants
  (file:line, mutation) for `lohuwika-core`, `lohuwika-spice`, `lohuwika-math`,
  `lohuwika-cosim`.
- R4: `scripts/mutants-compare.py A B` reads two `outcomes.json` of
  cargo-mutants and prints three counts and lists: caught only by A, only by B,
  by both. Exit 0.
- R5: `.github/workflows/mutants.yml`: nightly `lohuwika-core`,
  `lohuwika-spice`, `lohuwika-math`, `lohuwika-cosim`; weekly all other crates;
  also `workflow_dispatch`. Split into shards so that no job exceeds the CI job
  time limit (measure the runtime first). Reports as artifact. Missed mutants never fail the
  job. R2 case fails the job.
- R6: `docs/TESTING.md` section "Mutation tests": commands, meaning of the four
  counts, rule "replace old tests only if new tests catch ≥ as many mutants
  (R4)".

## Edge cases and errors

- Unknown crate name: exit 2, `mutants: unknown crate <name>`.
- R4 file missing or not JSON: exit 2, `mutants-compare: cannot read <file>`.
- Mutant hangs: cargo-mutants timeout (default rule of the pinned version), counted as `timeout`.

## Affected areas

- `scripts/mutants.sh`, `scripts/mutants-compare.py` (new)
- `.github/workflows/mutants.yml` (new, protected folder)
- `docs/MUTATION_BASELINE.md` (new), `docs/TESTING.md`
- `THIRD_PARTY.md`: tool row `cargo-mutants` with version, licence, reason

## Out of scope

- No test change, no new test. Missed mutants become later tickets.
- No change to `rust.yml`.

## Decisions and assumptions

- 2026-12-21: core crates nightly, rest weekly, report only (Henry).
- 2026-12-21: `cargo-mutants` is a CI tool, not a crate dependency; installed with `cargo install --locked` and pinned version (assumed).
- 2026-12-21: licence of `cargo-mutants` to check from its repository before use and write in `THIRD_PARTY.md` (assumed MIT, not verified).
- 2026-12-21: whole-workspace tests, because tests of 212 sit in `lohuwika-cli`; shards because of the size of `core` and `spice` (assumed).
