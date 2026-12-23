# 030 - Progress

Updated: 2026-12-23 05:45 UTC

## State

Code, tests and docs are complete. Nothing is committed yet. The full run and the merge are open.

- Core: `crates/lohuwika-core/src/sim/circuit/transient/shooting.rs`, `Circuit::shoot`, `Settings::shoot`,
  `SimResult::shoot`.
- CLI: `crates/lohuwika-cli/src/shoot_cmd.rs`, options in `lib.rs`, comment line in `table_file.rs`, `emi` skips it.
- Docs: `docs/api/shooting.md`.

## Next step

Merge `dev`, full run, `SUMMARY.md`, archive.

## Decisions and assumptions

- 2026-12-23: The code is a child module of `transient`, not `src/shooting.rs`: it needs the private state of the
  engine. `transient.rs` gets one line, because LoHuWiKa#252 changes that file.
- 2026-12-23: States are node voltages with a capacitance and inductor currents. Switches and gate drivers are
  carried over and must end as they started.
- 2026-12-23: State machines, power monitors and delayed sources are refused: new code E0365.
- 2026-12-23: A source that does not repeat never passes silently. If Newton fails: E0360 or E0363 and a warning
  with the source. If Newton works: new code E0366. A change after the second period is only a notice, so load
  steps stay possible.
- 2026-12-23: New code E0367: the period is longer than the run.
- 2026-12-23: Difference quotients use the time steps of the first period and a 100 times smaller Newton
  tolerance. With free steps `Phi` jumps by the local error: buck needed 6 iterations, now 4, and a bipolar
  amplifier did not converge.
- 2026-12-23: Converged needs also a Newton step within `reltol` of the run. Else a slow state counts as
  settled after one period.
- 2026-12-23: A second period from t = T checks the solution, within the accuracy of the run.
- 2026-12-23: Always the general solver, at least 50 steps per period, no `--fast`. `phi` always belongs to `x0`.
- 2026-12-23: `--steady`, `--cosim`, `--power`, `--reuse`, `--format bin`, `.step`, `--mc`, `--wc`, `.op`, `.dc` are
  refused with `--shoot`; `--cache` is off. The key text has a `shoot` line only when it is used.
- 2026-12-23: E0362 is printed as `lohuwika: error E0362: ...`, the form of every wrong option value (E0321,
  E1052). `eval.md` C2 writes `error[E0362]`. The API gives `E0362: shooting: period must be > 0`.

## Ideas

- The compiled solver for the run after the shooting: it would be faster for long outputs.
- `--format bin` with the report of the shooting in the table file.

## Rejected approaches

- Free time steps for the difference quotients: noise of the step control, see above.
- Changes of 1 % for the quotients: 20 mV at a base is not small against the thermal voltage.
- "No solution" (E0363) after a few steps that do not help: wrong for converters in discontinuous mode.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core --test shooting --test stepwise` | 5 passed; 18 passed |
| `cargo test --release -p lohuwika-cli --test shooting --test test_pairs` (C1 to C13) | 27 passed; 3 passed |
| `cargo test --release -p lohuwika-core -p lohuwika-cli -- --skip speed_medium --skip speed_slow` | 1610 passed in 135 suites; 1 suite with 1 failure, see "Open problems" |
| clippy, whole workspace, all targets | clean |
| 123 netlists of the repository without `--shoot`, binary of the base against the new one: exit code, CSV, messages (47 exit 0) | 0 differ |

C6: largest deviation from the last period of the 20 ms run is 0.001 of the limit (own script, 20 times, all columns).

C10, median of 5, whole process with CSV file, no LTO, machine shared with other builds:

| Run of `buck.cir` | Time |
|---|---|
| `--shoot 1e-5`, `.tran` of one period | 0.044 s |
| `--shoot 1e-5`, 6 ms as in the file | 1.07 s |
| settled run, 20 ms | 1.38 s (base: 1.39 s) |
| 6 ms without `--shoot`, not settled | 0.56 s (base: 0.53 s) |

## Test changes

None.

## Open problems

- `progress::prog019_c05_c06_lines_never_go_back` (LoHuWiKa#019) failed once at a machine load above 20, then passed
  45 of 45 times. The test expects no `eta_s` in the middle of the run, but there is one when the run
  takes over 1 s. This ticket does not touch that code. The test is unchanged.
- A converter in discontinuous mode with undamped ringing of the switching node ends with E0360. With a snubber
  it converges in 8 iterations. Documented.
- Newton can find an unstable periodic solution. Documented, not detected.
- The run after the shooting uses the general solver: 6 ms take about twice as long as without `--shoot`.

Test change TC-030-1: see docs/TEST_CHANGES.md.
