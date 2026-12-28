# 083 - Progress

Updated: 2026-12-23 14:15 UTC

## State

- Core module `sim::circuit::hb` (sources, elements, newton, gmres, stability), importer `import/harmonic.rs`, CLI
  `hb_cmd.rs`, option `--hb-time`, docs `docs/api/hb.md`, tests `lohuwika-cli/tests/harmonic_balance.rs`.
- `ticket/031-period-cache--batch` is merged into the branch.

## Next step

Full test run and merge (coordinator).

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

## Rejected approaches

- Growth of a disturbance by the state-transition matrix of the shooting: it follows the transient, which leaves an unstable
  solution at once, and it did not end within 50 s on a mains bridge.
- Sources that grow slowly from 0 (continuation) as second try: the transient start needs far fewer steps.
- Gear or backward Euler for the check transient: long steps damp a fast growth.

## Tests

See `SUMMARY.md` of the coordinator.

## Test changes

None.

## Open problems

- `--shoot` on a mains bridge with 0.5 ohm source resistance does not end within 50 s. Not touched here.
