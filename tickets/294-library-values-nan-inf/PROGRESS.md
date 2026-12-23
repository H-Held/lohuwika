# 294 - Progress

Updated: 2026-12-23 07:40 UTC

## State

Code, tests and docs are done. The full run and the merge are open.

## Next step

Review, full run, `SUMMARY.md`, merge.

## Decisions and assumptions

- 2026-12-23: no new code. A field gives E0033 "`<key>` in <place> is not a finite number", an expression E0080 "`1e999` is too
  large", a cell of a curve file E0091, a measurement file E0263 as before. Why: E0033 already stood for infinite inductor values.
- 2026-12-23: R2 has no case. The specification gives infinity no meaning anywhere; "no limit" is written by leaving the key out.
- 2026-12-23: numbers in expressions count too, with their suffix (`1e300g`). Why: the engine refused them already with E0209, only
  the check accepted them, so no library that runs today is refused.
- 2026-12-23: a value of a measurement file must also be finite in SI units (`1e308` in `rpm`).
- 2026-12-23: the pairs of `[inductor]` (`l_vs_current`, ...) and `coupling` keep their old messages. They refused these values before.
- 2026-12-23: the tests copy the valid fixtures. New fixtures below `library/tests` would need entries in the skip list.

## Rejected approaches

- One check of the whole TOML tree: it reports twice where a field has its own range check.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat`, `-p lohuwika-spice`, `-p lohuwika-cli` (`test_pairs`, `docs_commands`, `library_parts`, `loads`, `stimulus`), without slow classes | 725 passed; 0 failed; 2 ignored (C++ program) |
| clippy, whole workspace; `cargo fmt --check` | clean |
| `target/fuzz.py` (not committed): every number of the valid fixtures and of `library/parts` replaced by `nan` or `1e999`, one at a time | all refused; the only accepted ones are names of nodes |

Before the fix, the 4 tests of `finite.rs` and `numbers_must_be_finite_in_si_units` failed, for example `limits nan`: "left:
(Some(0), []), right: (Some(1), ["E0033 limits.toml:37 `max` in limit `v_max` is not a finite number"])".

## Test changes

None.

## Open problems

- A unit conversion of a measurement column can still overflow above about 1e306 (rad/s to rpm).
