# 083 - Progress

Updated: 2026-12-29 23:00 UTC

## State

- Core module `sim::circuit::hb` (sources, elements, newton, gmres, stability), importer `import/harmonic.rs`, CLI
  `hb_cmd.rs`, option `--hb-time`, docs `docs/api/hb.md`, tests `lohuwika-cli/tests/harmonic_balance.rs`.
- `ticket/031-period-cache--batch` and `origin/dev` (568e4aa3, with 081, 216, 222, 316) are merged into the branch.
- Charge elements and `ddt()` of LoHuWiKa#216 are solved as `j k w Q_k`, tested against a formula, a plain capacitor and a
  long transient.

- 2026-12-29: everything is committed and pushed. CI run 52628551827: Linux and `cargo deny` green. Windows: only the 5 tests of `lohuwika-mcp --test mcp_http` fail, as on `dev` (LoHuWiKa#342). Cargo stops there, so the crates after `lohuwika-mcp` did not run on Windows.
- The merge of `origin/dev` (568e4aa3) is finished; only `CHANGELOG.md` had a conflict.

## Next step

Merge `dev`, full test run (all time classes), `SUMMARY.md`, merge into `dev`. Waits for LoHuWiKa#342: until then Windows CI is red.

## Decisions and assumptions

- 2026-12-23: unknowns are the currents of the elements with changing slope, solved with GMRES. The matrix of all
  nodes times all harmonics is too large.
- 2026-12-23: sources as exact Fourier coefficients. Samples of an edge would alias.
- 2026-12-23: 15 Newton steps from the operating point, then 85 from the fifth period of a transient. A mains bridge does
  not converge from the operating point alone.
- 2026-12-23: a transient of 20 periods checks every solution (E1157). The equations have solutions that no real circuit
  shows: a Schmitt trigger gave one, 57 to 118 % wrong.
- 2026-12-23: a second solution with twice the harmonics gives the accuracy. The printed one keeps the wanted number,
  because C5 needs its error.
- 2026-12-23: C6 uses a switch that its own output controls. Ordinary converters do converge.

- 2026-12-28: a pulse without `per` is refused (E1153). The importer would take the sum of its edges as the period.
- 2026-12-28: ferrite beads use their inductor and resistor, not the tables of `.ac`: `.hb` equals the transient.
- 2026-12-28: C3 uses 80 harmonics. With 20 the corners of the clipped waveform are up to 10 % off; the first harmonics
  are not.

## Rejected approaches

- Growth of a disturbance by the state-transition matrix of the shooting: it follows the transient, which leaves an unstable
  solution at once, and it did not end within 50 s on a mains bridge.
- Sources that grow slowly from 0 (continuation) as second try: the transient start needs far fewer steps.
- Gear alone for the check transient: long steps damp a fast growth. It is the second try when the trapezoid needs too many
  steps.

## Tests

See `SUMMARY.md` of the coordinator.

## Test changes

None.

## Open problems

- The mains bridge takes 13 s with 100 harmonics, and its stability check ends without an answer (notice).
- `--shoot` on a mains bridge with 0.5 ohm source resistance does not end within 50 s. Not touched here.
