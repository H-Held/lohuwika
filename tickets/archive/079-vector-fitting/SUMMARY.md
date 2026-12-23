# 079 - Summary

- Result: `lohuwika fit rational <data.csv> --order <n> [-o <model.cir>]` turns an impedance or transfer curve
  into a subcircuit for `.tran` by relaxed vector fitting; `--form rlc`, `--kind transfer`, `--passive`.
  Docs: [fit-rational.md](../../../docs/api/fit-rational.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/079-vector-fitting/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | one `laplace=` source of order 1 or 2 per pole or pair, in series, not one source for all | one polynomial loses digits with a high order and MHz frequencies; `laplace=` ends at order 20 |
| 2026-12-23 | new option `--kind impedance\|transfer`, default `impedance` with two pins | the two need other pins; `--passive` and `--form rlc` only make sense for an impedance |
| 2026-12-23 | the current is measured with a series resistor, a source takes its voltage back | the engine has no current controlled source |
| 2026-12-23 | `--form rlc`: a part that needs negative values stands beside the path with controlled sources, the report counts them | the engine refuses negative R, L, C |
| 2026-12-23 | every point counts with its relative error | the report is in dB |
| 2026-12-23 | the end of the iteration is decided by the error, not by the poles | poles without effect never settle |
| 2026-12-23 | `passive: no` is exit 0 with a warning; without `-o` only the report | the fit itself is done |
| 2026-12-23 | new codes E1132 (damaged CSV, header, frequency not above 0, value 0) and E1133 (output is the input) | the ticket names no code |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-math` | 51 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --lib --test fit --test laplace --test test_pairs --test docs_commands` | 125 passed; 0 failed |
| clippy, whole workspace | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2684 passed 0 failed 17 ignored (batch of 267 243 079) |

- C1 to C11: `crates/lohuwika-cli/tests/fit.rs`; C3 also in `vector_fit.rs`.
- Tolerance circuit against model in a transient: 1e-3 of the peak (`reltol`). Both circuits share the time steps, and the
  integration method gives a linear system the same values in any form.

## Test changes

None.

## Not verified, open points

- `--passive` is checked on a dense grid with a search in every valley. This is no proof between the points.
- C4 with `.ac` not run: LoHuWiKa#065 is not on `dev`. The transient way ran.
- No measured data of a real part was tried, only computed curves with and without noise.
- The full texts of the papers were not opened; titles, volumes and pages were checked.
- E1133 uses a local check. It can use the helper of LoHuWiKa#271 later.
