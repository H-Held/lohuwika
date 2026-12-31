# 384 - Test rebuild, first round: faster runs, tests per level, exact references

- Status: in-progress
- Difficulty: expert (all test programs of `lohuwika-cli`, library reader, layout solver)
- Task: none
- Requested by: Henry
- Locked by: H-Held
- Base: dev
- Branch: ticket/384-test-rebuild
- Merge into: dev
- Needs: none
- Related: 054, 210, 365, 373
- Decision: none
- Version impact: Z

## Goal

The full test run is slow and most tests start the program. Henry wants shorter runs, more small tests, and references from mathematics instead of only another simulator. No check gets weaker.

## Requirements

- R1: `--library` reads only folders that can hold a match and parses every part once. Same parts, same output.
- R2: `scripts/test-levels.py` counts the tests per level (unit, integration, end to end, doc). `docs/TESTING.md` defines the levels.
- R3: Tests over 2 s are in `speed_medium`. No test gets a lower class.
- R4: `lohuwika-cli` has fewer test programs. A test file that is not registered is reported.
- R5: Slow sweeps of one part and `layout dc`, `emi` and `scenario` run faster with the same bytes in the output.
- R6: The limit tests of the parts also check conservation of current, charge and energy.
- R7: `layout dc` is checked against exact solutions: equal squares, corner, ring, width step.
- R8: No test is deleted, no tolerance is loosened, no oracle data is changed.

## Edge cases and errors

- A balance that the rounding of the output hides: named in the summary, not reported as checked.

## Affected areas

- `crates/lohuwika-libformat/`, `crates/lohuwika-layout/`, `crates/lohuwika-math/`: speed, same bits.
- `crates/lohuwika-cli/tests/`, `crates/lohuwika-layout/tests/`, `scripts/`, `docs/TESTING.md`, `docs/TEST_PAIRS.md`.

## Out of scope

- Mutation baseline (210), missing tests of cleanup 365 (373).
- `lohuwika-libcheck` tests without a program start: later round.
- Errors of models and solver found here: 385 to 390.

## Decisions and assumptions

- 2026-12-31: Henry ordered the rebuild and the push to `dev`. The work was done locally before the ticket existed.
