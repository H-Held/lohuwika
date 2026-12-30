# 221 - Progress

Updated: 2026-12-30 14:00 UTC

## State

R1 to R7 done on the local branch, not pushed. **No lock was set on `dev`:** Henry asked for local work on a laptop
ahead of the board. Before a push: set the lock, merge `dev`, full test run, `SUMMARY.md`.

## Next step

Lock, merge of `dev`, all tests of all time classes on a fast machine, then the merge steps of WORKFLOW.md.

## Design

- No new device kind. The importer builds a VDMOS from devices of the engine: channel (`B` source with exact slopes),
  gate-drain charge (charge element of LoHuWiKa#216), body diode with its junction charge, `cgs`, `rds`, and `rd`, `rg`, `rs`,
  `rb` with inner nodes. So `.op`, `.dc`, `.ac`, `.tran`, `.hb`, `--shoot` and pin currents work without changes.
- Laws in `crates/lohuwika-core/src/sim/circuit/vdmos.rs`, mapping in `Importer::vdmos`.
- The compiled transient solver refuses charge elements, so a VDMOS runs on the general solver.

## Decisions and assumptions

- 2026-12-30: position of the elements, defaults and signs measured with ngspice 46 (library of KiCad 10), not taken from
  its source text. Body diode and `rds` are outside of `rd` and `rs`.
- 2026-12-30: the channel takes the GMIN of its `B` source off again. ngspice has GMIN only at the body diode; R2 and R5
  compare currents.
- 2026-12-30: `theta`, `mtriode`, `subshift`, `bv`, `ibv`, `nbv`, `vj`, `m`, `fc`, `tt` in addition to R1: old models have them.
- 2026-12-30: `ron`, `qg`, `mfg` and unknown parameters are errors (R1), ngspice only warns.
- 2026-12-30: channel noise and temperature are left out with a message; ratings are an error.
- 2026-12-30: code LoHuWiKa#223 is already in `dev` (its branch is an ancestor of `origin/dev`), only its decision is open. No
  merge was needed for R6.
- 2026-12-30: C9 runs 10 periods (125 us) with a snubber at the switch node.

## Rejected approaches

- Switching circuit with `bv` and `tt` in the freewheel diode and no snubber: the transit time charge also acts in
  breakdown (SPICE model), which gives currents of 100 A and more without a meaning, in ngspice too.

## Measured against ngspice 46

| What | Largest difference | Limit |
|---|---|---|
| Id(Vds), 3 gate voltages (174 points) | 4.1e-10 | 1e-6 |
| Id(Vgs) (41 points) | 9.8e-10 | 1e-6 |
| P-channel, both directions (189 points) | 4.3e-10 | 1e-6 |
| Qg up to 10 V: 30.17 nC | 9.5e-6 | 2 % |
| Leakage, `rds` = 1 MOhm | 1.0e-6 | 1 % |
| By hand: `.ac` 100 kHz to 1 GHz, 4 bias points, both types | 4e-10 | - |
| By hand: `.ac` with the body diode at 0.6 V | 3.4e-3 (thermal voltage 25.85 mV, ngspice 25.865 mV) | - |
| By hand: `switching.cir`, load current / highest drain voltage, last period | 2.3767 A / 30.691 V, ngspice 2.3768 A / 30.700 V | - |

## Tests

| Command | Result |
|---|---|
| `cargo test --release --locked --no-fail-fast -p lohuwika-core -p lohuwika-spice -p lohuwika-cli` | 2938 passed; 1 failed; 9 ignored. The failure is the 1 s time limit of `project_sidecar::c20_check_reports_every_problem_with_its_place` (1.19 s) on the shared laptop |
| `cargo test --release --locked -p lohuwika-cli --test vdmos --test project_sidecar`, right after it | 16 passed; 0 failed. 43 passed; 0 failed |
| `cargo fmt --all --check`, `cargo clippy --locked -p lohuwika-core -p lohuwika-spice -p lohuwika-cli --all-targets -- -D warnings` | clean |

Not run: the other crates, `cargo deny`, Linux.

## Test changes

None.

## Open problems

- `.op` with a voltage source above `bv` across a plain diode does not converge (`E1040`), so also not with the body
  diode. Not caused by this ticket: `V1 d 0 60`, `D1 0 d dz`, `.model dz D(bv=60 ibv=1m)`. A `.dc` sweep to it works. Own ticket.
- `switching.cir` takes 2.9 s of the 10 s of C9 on a shared laptop.
- VDMOS in library parts (`type = "M"`) is not part of this ticket.
