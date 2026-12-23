# 316 - Progress

Updated: 2026-12-23 11:30 UTC

## State

R1 to R5 are done. One existing test needs a change, see "Test changes". The batch branch of 305 (with 307) is
merged into the branch.

## Next step

Decide TC-316-1. Then review, full test run and merge by the coordinator.

## Decisions and assumptions

- 2026-12-23: `Circuit::saturate` gives an inductor that exists its curve, as `couple` does for a coupling. Reason: the order of the devices stays.
- 2026-12-23: the value of the element is the inductance at 0 A, the table gives the shape: `L(I) = l * table(I) / table(first point)`. Reason: a given `inductance` and `.step` keep their effect. With the default value the table counts as it is.
- 2026-12-23: coupled windings stay constant, with a warning. Reason: the core has no coupled saturation, and a constant M next to a falling L gives no energy function: `generic_inductor_coupled` has L = 1.8 uH = M from 17 A on, then `L1 L2 - M^2` is 0, and with a stronger coupling it is negative.
- 2026-12-23: with `coupling = 0`, or one winding switched off, the table counts. Reason: these are single inductors.
- 2026-12-23: the bead tables count in `.ac`, `.loop` and `.noise`. Reason: R2 and C2 ask for it. The core had the parts: `FerriteBead`, devices with a value per frequency, the operating point. New is only their connection, `Circuit::ferrite_bead`.
- 2026-12-23: L and R of the bead get the same real factor. Reason: the tables have no phase. So the phase stays that of the model, and the bead stays passive.
- 2026-12-23: the DC resistance comes on top of the table. Reason: it does not fall with the current. At 3 A and 100 MHz this is 4.047 Ohm, not 4 Ohm.
- 2026-12-23: below 1 MHz the factor of 1 MHz holds, not the impedance. Reason: 5 Ohm at 1 kHz would be wrong for an inductor.
- 2026-12-23: no warning in `.op` and `.dc`. Reason: at DC an inductor is a short, no table is missing.
- 2026-12-23: several `L` elements in a part that is not `coupled`: warning. Reason: the table names no element.

## Ideas

- Saturation of coupled windings: a leakage part per winding and one common flux, `phi = (1 - |k|) F(i1) + |k| F(i1 + s i2)`. It stores energy correctly. New solver work, own ticket.

## Rejected approaches

- Bead tables in a transient: needs a fitted network for the frequency and a new nonlinear element.
- `l_vs_current` for coupled windings with constant M: see above.
- Silence for the coupled part below its rated current: a limit without a reason, and R3 forbids it.

## Tests

| Command | Result (summary line) |
|---|---|
| netlists of the report, old and new program | 5 A and 5.858333 A at 50 us; bead with 3 A at 100 MHz: -40.996 dB and -12.142 dB (4.047 Ohm with the DCR) |
| `cargo test --release -p lohuwika-cli --test inductor_tables` (C1, C2, C3, C5, energy, `--shoot`, `.step`, `.noise`, both test commands) | 14 passed; 0 failed |
| fast tests of `lohuwika-cli`, in two parts | 1394 passed, 1 failed (TC-316-1), 4 ignored; 249 passed; 0 failed |
| fast tests of core, spice, libformat, libcheck, with doc tests | 1219 passed; 0 failed; 4 ignored |
| `lohuwika-libcheck check --deny-warnings library/` | 62 files: 0 errors, 0 warnings |
| C4: old and new program, `library-test library` and `run --library library` for the netlists of the repository without `cosim` in the name | 204 runs: 203 with the same bytes and exit code. `regress_170/short_no_trip.cir` ran into the time limit of 120 s on the loaded machine; run again without a limit: same CSV. A netlist with `generic_inductor`, `generic_capacitor`, the PCB spiral and the coupled part: same CSV in `.tran`, `.ac`, `.noise`, plus the new warning |
| clippy, whole workspace; `cargo fmt --all --check` | clean |

## Test changes

Proposed, not done: **TC-316-1**, `a_winding_that_is_off_gives_a_warning` in `crates/lohuwika-cli/tests/coupled_inductor.rs`.

- It fails: `assert_eq!((on.code, on.err.as_str()), (0, ""))` for a run with both windings and `coupling = -0.6`.
- Now `on.err` is `t.cir:4: warning: x1: l_vs_current of part 'generic_inductor_coupled' has no effect: coupled inductances are constant`.
- Reason: 307 gave the part `l_vs_current` after this test was written. R3 forbids the silence.
- By hand: the source is 1 V at 100 kHz, so the flux goes to 2 / (2 pi 100 kHz) = 3.18 uVs, 1.06 A. The table has 2.985 uH there and 2.8 uH at 10 A, the engine uses 3 uH. So the table has no effect, and the message is right.
- Change: expect exactly this text. The checks of the voltage and of the run with the winding switched off stay: there the table counts and the message stays the old one.

## Open problems

- `library-test` prints no warnings, also not the older ones. SPEC and `docs/api/library.md` say so.
