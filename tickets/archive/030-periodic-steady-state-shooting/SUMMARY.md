# 030 - Summary

- Result: `lohuwika run --shoot <period>` starts a run in the periodic steady state, found by Newton on the period
  map; `--shoot-iter`, `--shoot-tol`. API: `Circuit::shoot`, `ShootSettings`, `ShootResult` (`x0`, `phi`, `residual`,
  `iterations`), `Settings::shoot`. Docs: [shooting.md](../../../docs/api/shooting.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/030-periodic-steady-state-shooting/PROGRESS.md` on the ticket branch, the commit
  before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the code is `sim/circuit/transient/shooting.rs`, not `src/shooting.rs` | it needs the private engine state; `transient.rs` gets one line only (LoHuWiKa#252) |
| 2026-12-23 | states: node voltages with a capacitance, inductor currents; switches and gate drivers must end as they started | all other values follow |
| 2026-12-23 | new code E0365: state machines, power monitors, delayed sources are refused | shooting cannot set their memory |
| 2026-12-23 | new code E0366, or a warning beside E0360 and E0363: a source does not repeat with the period | no silent success (C11) |
| 2026-12-23 | a source that changes only after the second period gives a notice | load steps from the steady state stay possible |
| 2026-12-23 | new code E0367: period longer than the run | the output shows at least one period |
| 2026-12-23 | difference quotients with the time steps of the first period and a 100 times smaller Newton tolerance | with free steps the period map jumps by the local error |
| 2026-12-23 | converged needs also a Newton step within the accuracy of the run, and a second period that ends in the same state | a slow state counts as settled else |
| 2026-12-23 | general solver, at least 50 steps per period, no fast mode, also in the run after the shooting | the state is set there |
| 2026-12-23 | refused with `--steady`, `--cosim`, `--power`, `--reuse`, `--format bin`, `.step`, `--mc`, `--wc`, `.op`, `.dc`; cache off | no meaning, or no place for the comment line |
| 2026-12-23 | E0362 is printed as `lohuwika: error E0362: ...`, C2 writes `error[E0362]` | form of every wrong option value (E0321, E1052) |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test shooting` (C1 to C13) | 27 passed; 0 failed |
| `cargo test --release -p lohuwika-core --test shooting --test stepwise` | 5 passed; 18 passed |
| all fast tests of `lohuwika-core` and `lohuwika-cli` before the merge of `dev` | 1610 passed; 1 failed under load, then passed 45 of 45 times (last point below) |
| 123 netlists without `--shoot`, binary of the base against the new one: exit code, CSV, messages (47 exit 0) | 0 differ |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2860 passed 0 failed 17 ignored (batch of 286 030 234 015 235) |

C6: largest deviation from the last period of the 20 ms run: 0.001 of the limit.

C10, `buck.cir`, median of 5, whole process with CSV, no LTO, machine shared with other builds:

| Run | Time |
|---|---|
| `--shoot 1e-5`, one period | 0.044 s |
| `--shoot 1e-5`, 6 ms as in the file | 1.07 s |
| settled run, 20 ms | 1.38 s |
| 6 ms without `--shoot`, not settled | 0.56 s |

## Test changes

- TC-030-1: `prog019_c05_c06_lines_never_go_back` damages `eta_s` in the way that fits the line; it failed on a loaded machine.

## Not verified, open points

- The times were not measured on an idle machine and not with the release profile (LTO).
- The run after the shooting uses the general solver, about 2 times slower than the compiled one here. The gain
  is large only with a short `.tran`.
- A converter in discontinuous mode with undamped ringing ends with E0360; with a snubber it converges.
- An unstable periodic solution can be found and is not marked.
- 031 and 173 can start on this.
