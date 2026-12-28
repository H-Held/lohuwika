# 316 - Summary

- Result: `l_vs_current` of a library part counts in `.tran`, `--shoot`, `.step`, `lohuwika test`, `library-test`, and at the
  operating point in `.ac`, `.loop`, `.noise` and `.pz`. The ferrite bead tables count in `.ac`, `.loop` and `.noise`. Where a table has
  no effect, there is one warning per instance. Docs: [inductors.md](../../../docs/parts/inductors.md),
  [SPEC.md](../../../library/SPEC.md#134-inductor-data-inductor).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/316-inductor-tables-no-effect/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

| Table | `.tran`, `--shoot`, `test`, `library-test` | `.ac`, `.loop`, `.noise` | `.pz` | `.op`, `.dc` |
|---|---|---|---|---|
| `l_vs_current` | yes | yes, at the operating point | yes, at the operating point | not needed |
| `l_vs_current`, `coupling` not 0 | no, warning | no, warning | no, warning | not needed |
| bead tables | no, warning | yes, at the operating point | no, warning: L and R of the model | not needed |

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the value of the element is the inductance at 0 A, the table gives the shape | a given `inductance` and `.step` keep their effect |
| 2026-12-23 | coupled windings stay constant, with a warning | the core has no coupled saturation; a constant M next to a falling L has no energy function |
| 2026-12-23 | with `coupling = 0` or one winding switched off the table counts | these are single inductors |
| 2026-12-23 | bead: L and R get the same real factor, the phase stays that of the model | the tables have no phase; the bead stays passive |
| 2026-12-23 | bead: the DC resistance comes on top; outside of the table the factor of the end point holds | the resistance does not fall with the current; 5 Ohm at 1 kHz would be wrong |
| 2026-12-23 | new `Circuit::saturate`, `Circuit::ferrite_bead`, `Linear::notices`, `Linear::pole_zero_notices`, `PartDef::inductor` | they connect what the core has; the order of the devices stays |
| 2026-12-23 | `.pz`: a bead has L and R of the model and a warning, no E1182; `l_vs_current` counts at the operating point | a table over the frequency has no poles, but a filter with a bead keeps the poles of its model |

## Tests

| Command | Result (summary line) |
|---|---|
| netlists of the report, old and new program | 5 A and 5.858333 A at 50 us; bead with 3 A at 100 MHz: -40.996 dB and -12.142 dB (4.047 Ohm with the DCR) |
| `cargo test --release -p lohuwika-cli --test inductor_tables` (C1, C2, C3, C5, energy, `--shoot`, `.step`, `.noise`, both test commands) | 14 passed; 0 failed |
| fast tests of `lohuwika-cli`, in two parts | 1394 passed, 1 failed (TC-316-1), 4 ignored; 249 passed; 0 failed |
| fast tests of core, spice, libformat, libcheck, with doc tests | 1219 passed; 0 failed; 4 ignored |
| `lohuwika-libcheck check --deny-warnings library/` | 62 files: 0 errors, 0 warnings |
| C4: old and new program, `library-test library` and `run --library library` for the netlists of the repository without `cosim` in the name | 204 runs: 203 with the same bytes and exit code. `regress_170/short_no_trip.cir` ran into the time limit of 120 s on the loaded machine; run again without a limit: same CSV. A netlist with `generic_inductor`, `generic_capacitor`, the PCB spiral and the coupled part: same CSV in `.tran`, `.ac`, `.noise`, plus the new warning |
| after the merge of 067: `--test inductor_tables` (new: `.loop`, four tests of `.pz`) | 19 passed; 0 failed |
| after the merge of 067: fast tests of core, math, spice, libformat, libcheck, with doc tests | 1295 passed; 0 failed; 4 ignored |
| after the merge of 067: fast tests of `lohuwika-cli` | two parts: 801 passed, 3 ignored; 870 passed, 1 ignored; 0 failed |
| clippy, whole workspace; `cargo fmt --all --check` | clean |
| full local run after the merge of `dev` | 3526 passed 0 failed 20 ignored (batch of 322 299 031 316) |

## Test changes

TC-316-1, commit d6dedf6f: `a_winding_that_is_off_gives_a_warning` (`crates/lohuwika-cli/tests/coupled_inductor.rs`) expects the
warning about `l_vs_current` of the coupled part. 307 gave this part the table, so R3 asks for the warning. Calculation by hand
in the test and in [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).

## Not verified, open points

- Coupled windings do not saturate. An idea for a model with correct energy is in `PROGRESS.md`; it needs its own ticket.
- `library-test` prints no warnings, as before. SPEC says so.
- `--mc` changes only elements of the netlist, not parameters of parts, as before.
- Windows, the medium and slow tests and the comparison with the C++ programs were not run here.
