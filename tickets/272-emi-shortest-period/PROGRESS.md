# 272 - Progress

Updated: 2026-12-23 03:45 UTC

## State

Code, new test and docs done. Not committed. One existing test holds the old text and fails until its test change
is approved, see Test changes.

## Next step

Decide the test change, then full test run and merge by the coordinator.

## Decisions and assumptions

- 2026-12-23: message and docs name 33.4 ns (`3.34e-8 s`): 1 / 30 MHz = 33.33 ns, rounded up to three digits.
- 2026-12-23: the limit itself stays 1 / 30 MHz. A period from 33.33 ns to 33.4 ns is still accepted.

## Rejected approaches

- Accept 33.3 ns: the first harmonic lies above 30 MHz then, so there is nothing to measure.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test emi` (C1, C2) | 13 passed; 0 failed |
| the same with the old `emi.rs` | `shortest_named_period_is_accepted` fails, 12 passed; 1 failed |
| `cargo test --release -p lohuwika-core --lib emi` | 4 passed; 1 failed: `runs_and_periods_that_do_not_fit`, see below |
| clippy, whole workspace | clean |

## Test changes

Needed, not done: TC-272-1, `emi::tests::runs_and_periods_that_do_not_fit` (`crates/lohuwika-core/src/emi.rs`):
`3.33e-8 s` becomes `3.34e-8 s` in the expected text.

- Evidence: 1 / 30 MHz = 3.3333e-8 s, so 3.33e-8 s is refused by the same message that names it.
- Still detects errors: with the old message the changed test fails.

## Open problems

- TC-272-1.
