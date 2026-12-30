# 083 - Summary

- Result: `.hb <f0> <n>` calculates the periodic steady state by harmonic balance: amplitude and phase per harmonic, one period over
  time with `--hb-time`. Every solution is checked with a transient.
- Merged into: dev, in one batch with 037, 178, 218. Version impact: Y.
- Last complete progress: `tickets/083-harmonic-balance/PROGRESS.md` at commit `5da8c6e1`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | Unknowns are the currents of the elements with changing slope, solved with GMRES | the matrix of all nodes times all harmonics is too large |
| 2026-12-23 | Sources as exact Fourier coefficients | samples of an edge would alias |
| 2026-12-23 | 15 Newton steps from the operating point, then 85 from the fifth period of a transient | a mains bridge does not converge from the operating point alone |
| 2026-12-23 | A transient of 20 periods checks every solution (E1157) | the equations have solutions that no real circuit shows: a Schmitt trigger gave one, 57 to 118 % wrong |
| 2026-12-23 | A second solution with twice the harmonics gives the accuracy; the printed one keeps the wanted number | C5 needs its error |
| 2026-12-23 | C6 uses a switch that its own output controls | ordinary converters do converge |
| 2026-12-28 | A pulse without `per` is refused (E1153) | the importer would take the sum of its edges as the period |
| 2026-12-28 | Ferrite beads use their inductor and resistor, not the tables of `.ac` | `.hb` equals the transient |
| 2026-12-28 | C3 uses 80 harmonics | with 20 the corners of the clipped waveform are up to 10 % off |

## Rejected approaches

- Growth of a disturbance by the matrix of the shooting: leaves an unstable solution at once, over 50 s on a mains bridge.
- Sources that grow slowly from 0 as second try: the transient start needs far fewer steps.
- Gear alone for the check transient: long steps damp a fast growth. It is the second try.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `3cacef9d` (batch of 037, 083, 178, 218 on `dev` with 113 and 342; Linux, local) | 4127 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here); they pass in the CI |
| CI 52725063173 at `3cacef9d` | cargo deny, `ubuntu-latest` and `windows-latest` green |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |

C1 to C10: `lohuwika-cli/tests/harmonic_balance.rs`; `sim/circuit/hb/tests.rs` compares every kind of part with a long transient.

## Test changes

None.

## Not verified, open points

- A mains bridge takes 13 s with 100 harmonics, and its stability check ends without an answer (notice).
- `--shoot` on a mains bridge with 0.5 ohm source resistance does not end within 50 s. Not touched here.
