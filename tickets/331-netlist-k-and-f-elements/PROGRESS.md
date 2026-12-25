# 331 - Progress

Updated: 2026-12-26 01:30 UTC

## State

Code, tests, ngspice references and docs done. Merge blocked by
[decision 2026-12-25-331-basic-golden-k-line](../../decisions/open/2026-12-25-331-basic-golden-k-line.md):
the protected golden file `engine-golden/cli/basic.stderr` still expects
`basic.cir:25: error: k1: coupled inductors are not supported`, so
`every_cli_golden_case_matches_byte_for_byte` fails (the only failing test known).

- `flatten.rs`: K keeps every word but the last as inductor names, the last as factor; no report.
- `import/coupled.rs` (new): K and F are mapped after all other elements (names may come later;
  device order of the rest unchanged). K uses `Circuit::couple` (LoHuWiKa#287), F uses
  `Circuit::controlled_source` with the control `#I<vsense>` and ground: linear gain on both
  solvers, in `.ac` and `.noise`. No change in `lohuwika-core` (330 works on the solver).
- `import/nets.rs`: F is no DC path, as I.
- Coupled inductors are taken out of `Simulation::set_values`: a new value of one needs a new
  import, because M changes too (`.step` of an inductance with K).
- Errors E1480 to E1489: [docs/api/coupled-and-current-controlled.md](../../docs/api/coupled-and-current-controlled.md).
- ngspice 47 references in `crates/lohuwika-spice/tests/data/k_f/` (`gen_ngspice.sh`). Largest
  deviation in `k.cir`: 0.096 % (`v(b)`, `i(lv)`), limit 1 %.

## Next step

Lock released with status `blocked` on 2026-12-26. Whoever takes it next: set a new lock, read this file.


Wait for Henry's answer. Option A: delete the line in `basic.stderr` (trailer `Decision:`).
Option B: `golden_stderr` in `crates/lohuwika-cli/tests/cli_binary.rs` removes exactly this line
for `basic` (new TC). Then merge as in WORKFLOW.md.

## Decisions and assumptions

- 2026-12-25: K and F are mapped after all other elements, so lines may name inductors and
  sources defined later (as ngspice) and netlists without K or F keep their devices (R4).
- 2026-12-25: more than two inductors in one K line: error E1486 (ngspice takes two too). One K
  line per pair works.
- 2026-12-25: `|k| = 1` is refused as `|k| > 1` (E1481). The core refuses it (singular
  inductance matrix, E1371 of LoHuWiKa#109). ngspice accepts 1. Deviation from the ticket text
  "`|k| > 1`".
- 2026-12-25: F senses only independent V sources (as ngspice), not B or inductors.
- 2026-12-25: codes E1480 to E1489 chosen (free, no ticket branch uses them).
- 2026-12-25: ngspice 47 built from the source tarball of sourceforge (none on the machine).
- 2026-12-25: the transient comparison takes every sample of the run and interpolates the
  ngspice table, which is several times finer at the edges. The other way round measured the
  interpolation error of the coarser run (1.5 % during the 10 ns edge).

## Rejected approaches

- New core API for a current-controlled source: not needed, `controlled_source` with `#I<n>`
  gives the linear gain path in both solvers.
- Supporting the LTspice form with 3 or more inductors per K line: no positive-definiteness check
  exists; ngspice has the two-inductor form only.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-spice --no-fail-fast` | all ok (netlist_k_f: 9 passed) |
| `cargo test --release --locked -p lohuwika-cli --no-fail-fast -- --skip speed_medium --skip speed_slow` | 2 failed: `cli_binary` (golden basic, decision), `report` c5 (fixed by TC-331-6, now 18 passed) |
| `cargo test --release -p lohuwika-cli --test netlist_k_f` | 6 passed |
| `cargo test --release --locked -p lohuwika-core --no-fail-fast -- --skip speed_medium --skip speed_slow` (dev-dependency on spice) | 580 passed, 0 failed, 2 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | clean |
| full run (all crates, all time classes) | not run: merge blocked anyway, and 5 full runs of other agents were queued on the machine lock. Run it at the merge |

## Test changes

TC-331-1 to TC-331-6, see [TEST_CHANGES.md](../../docs/TEST_CHANGES.md). Tests that asserted
"K / F not supported", and the differential list (C++ does not know K and F).

## Open problems

- The golden case `basic` (decision above).
- `import asc` still turns `K` lines into comments (docs/api/import-asc.md). Not in 331's scope.
