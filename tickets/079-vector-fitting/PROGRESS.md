# 079 - Progress

Updated: 2026-12-23 04:30 UTC

## State

Implementation, tests and docs are complete. Not committed yet: the coordinator reviews, commits and merges.

## Next step

Review, full test run, merge.

## Decisions and assumptions

- 2026-12-23: every pole or pair is an own `laplace=` source of order 1 or 2, in series. The ticket says one source. One
  polynomial loses digits with a high order and MHz frequencies, and `laplace=` ends at order 20.
- 2026-12-23: new option `--kind impedance|transfer`, default `impedance` (two pins). A subcircuit for an
  impedance needs other pins than one for a transfer function. `--passive` and `--form rlc` only with an impedance.
- 2026-12-23: the engine has no current controlled source. A series resistor measures the current; a source takes
  its voltage back when the model has no such resistor.
- 2026-12-23: `--form rlc`: the engine refuses negative R, L, C. A part that would need them stands beside the path with
  controlled sources. The report counts these parts.
- 2026-12-23: relative weights, because the report is in dB. The errors in dB compare sizes; the phase error has its own line.
- 2026-12-23: convergence: the error changes by less than 0.1 % (+ 1e-9) in two steps. Poles without effect never settle.
- 2026-12-23: poles stay between 1e-6 times the lowest and 1e6 times the highest frequency of the data.
- 2026-12-23: without `-o` only the report is printed. `passive: no` is exit 0 with a warning.
- 2026-12-23: the `s` term of an impedance is never negative (it is an inductor).
- 2026-12-23: new codes E1132 (damaged CSV, unknown header, frequency not above 0, value 0) and E1133 (output is the input).
  The ticket names none for these cases. A value of 0 is refused, because it has no level in dB.
- 2026-12-23: order limit 100. The local check for E1133 can use the helper of 271 later.

## Ideas

- Exact check of the passivity with the eigenvalues of the Hamiltonian matrix instead of a grid.
- `.ac` check of the model when 065 is merged.

## Rejected approaches

- Grid without refinement for the passivity: a range 2e-5 Ohm below 0 stayed between two points. Now the lowest point of every
  valley is searched too.
- One tank for a pair with a negative part, as difference of two passive ones: cancels digits with a high quality
  factor. Now two tanks, one per numerator term.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-math` | 51 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --lib --test fit --test laplace --test test_pairs --test docs_commands` | 125 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test cli --test usage_errors --test site` | 18 passed; 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |

## Test changes

None.

## Open problems

- Passivity is checked on a dense grid. This is no proof.
- C4 with `.ac` not run: 065 is not on `dev`. The transient way of C4 ran.
- Titles, volumes and pages of the papers were checked with a web search. The full texts were not opened; the code
  follows the method as known.
