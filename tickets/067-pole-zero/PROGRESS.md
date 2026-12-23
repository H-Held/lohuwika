# 067 - Progress

Updated: 2026-12-23 11:01 UTC

## State

Done. `.pz`, docs and tests. The branch contains `ticket/239-loop-gain` and `ticket/066-noise`, merged by hand.

## Next step

Full test run and merge.

## Decisions and assumptions

- 2026-12-23: QR on a reduced matrix instead of QZ. Infinite roots and roots at 0 are eliminated first, with the size of the
  rounding error next to every value. The Francis QR of LoHuWiKa#079 (`lohuwika_math::linalg::eigenvalues`) gives the first
  values, the method of Ehrlich and Aberth on the sparse matrix improves them.
- 2026-12-23: zeros are the roots of the matrix with one more row and column, not of a numerator polynomial.
- 2026-12-23: a list is checked with the logarithmic derivative of the determinant between 1 µHz and 1 PHz. What the check
  or the condition of a root does not confirm gets a warning or notice and stays in the table.
- 2026-12-23: poles are all natural frequencies of the circuit with this input. Hidden ones are a pole and a zero, with a
  notice. Nothing is cancelled silently.
- 2026-12-23: `vol` holds the input like a source, `cur` leaves it open. A V source directly between the input nets is the
  input; without one `.pz` adds it for the small signals only.
- 2026-12-23: new codes E1182 (delay), E1183 (no solution), E1184 (transfer function 0). With `pz`, E1184 comes after the
  table of the poles.
- 2026-12-23: a pole on the right gives a notice, exit code 0.
- 2026-12-23: loops in `linalg::both_sides` exchanged for the cache. Every sum keeps its order, so the bits stay.

## Rejected approaches

- Hard bounds of the rounding error in the elimination: they double with every step and hide real values in full matrices.
- A step by the Rayleigh quotient as the last improvement: worse where a node pair floats. It is only a second opinion for the
  error now.
- One fixed limit for "this value is 0": 14 of 8000 lists were wrong without a message, with the check over the whole
  range 4, outside of 1 µHz to 1 PHz or below the rounding.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-math -p lohuwika-core -p lohuwika-spice -p lohuwika-cli -- --skip speed_medium --skip speed_slow` | 2387 passed, 0 failed, 6 ignored (with doc tests) |
| `cargo test --release -p lohuwika-cli --test pole_zero speed_medium` | 1 passed (one run, 42 s on a busy machine) |
| after the merge of 239 and 066, before the own change: `ac_analysis`, `loop_gain`, `noise_analysis`, `test_pairs` | 28, 13, 17, 3 passed, 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | no findings |
| own calculation with exact fractions, 900 random circuits through the CLI | 880 the same without a message, 15 with a warning, 4 without a transfer function that the CLI gave as "not confirmed" or with a wrong zero at 0 (warned), 1 wrong: E1184 where a zero exists |
| the same for the solver alone, 8000 random determinants | 7551 right without a message, 214 right with one, 174 both "no solution", 57 wrong with a message, 4 wrong without |
| `eigenvalues` before and after the change of `both_sides` | same bits for 4003 matrices; n=300: 1.73 s to 0.89 s, n=600: 18.3 s to 11.8 s (median of 5, busy machine) |

## Test changes

None.

## Open problems

- No comparison with ngspice: not available here.
