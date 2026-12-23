# 067 - Summary

- Result: `.pz <in+> <in-> <out+> <out-> vol|cur pol|zer|pz` prints the poles and zeros of a transfer function in Hz.
  It says when a value is not certain, when the circuit is not stable and when a pole is also a zero.
  Docs: [pole-zero.md](../../../docs/api/pole-zero.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/067-pole-zero/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | QR on a reduced matrix instead of QZ; the QR of LoHuWiKa#079 gives first values, the method of Ehrlich and Aberth on the sparse matrix improves them | reuses the QR that is there; the second step removes the errors of the inverse |
| 2026-12-23 | the matrix is split into irreducible blocks first | equal stages behind buffers stay exact |
| 2026-12-23 | a second method checks every list between 1 µHz and 1 PHz; what fails gets a warning or notice | nothing may be dropped or invented silently |
| 2026-12-23 | hidden poles stay in the table, as a pole and a zero, with a notice | the user sees natural frequencies that the output does not show |
| 2026-12-23 | `vol` holds the input like a source, `cur` leaves it open; a V source between the input nets is the input | works with and without a source in the netlist |
| 2026-12-23 | new codes E1182 (delay), E1183 (no solution), E1184 (transfer function 0) | the ticket names only E1180 and E1181 |
| 2026-12-23 | a pole on the right is a notice, exit code 0 | the analysis itself succeeded |
| 2026-12-23 | loops of `linalg::both_sides` exchanged, same order of every sum | same bits, 1.5 to 1.9 times faster from 300 rows on |

## Rejected approaches

- Hard bounds of the rounding in the elimination: they double with every step and hide real values.
- One fixed limit for "this value is 0": 14 of 8000 lists were wrong without a message.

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
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 3444 passed 0 failed 17 ignored (batch of 067 313 314 315) |

## Test changes

None.

## Not verified, open points

- No comparison with ngspice (not available here). References are formulas and an own calculation with exact fractions.
- Below 1 µHz and above 1 PHz nothing is checked: a root there can be missing or stand at 0 without a message. An influence
  of the input below 1e-13 of the parts that cancel in it counts as none (E1184, exit code 1). Both are documented.
- Warnings can be too careful: about 3 % of the random lists that were right had one.
- Only ladders and square meshes were tried with more than 100 nodes. A mesh of 900 nodes took 152 s (one run, before the faster QR loops).
- The script of the reference calculation is not in the repository.
