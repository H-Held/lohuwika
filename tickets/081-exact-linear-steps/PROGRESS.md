# 081 - Progress

Updated: 2026-12-26 01:45 UTC

## State

Phase 1 measured, R2 met (lc7 -82 %, dense30 -82 % prototype; linexact -62 %, -63 %), phase 2
built: `.options linexact=1` (`sim/circuit/linexact.rs`, `lohuwika_math::expm`). Tests:
core `tests/linexact.rs` (13), golden `golden_cases_with_linexact` (C7, 17 eligible cases),
spice and cli tests. C8 done: `I + W` instead of `exp(W)` fails C7 in 4 cases. Report
`docs/design/081-exact-steps.md`, API doc `docs/api/linexact.md`, CHANGELOG, TASKS.

## Next step

Full test run (queued on the machine lock), C2 rerun at low load, merge.

## Decisions and assumptions

- 2026-12-26: Port coupling to nonlinear parts not built (R3 partly): the prototype's coupled
  exact steps had the same error as trapezoid steps on buck and mixed30 at every step size,
  so no gain; the transient solver is changed by other tickets now. Circuits with a nonlinear
  part fall back with the notice. Notice part name: `circuit`.
- 2026-12-26: The notice is a warning line (`warning: linexact: circuit not eligible: ...` on
  the CLI), the text as in the ticket.
- 2026-12-26: Benchmark with the example `exact_steps`, not `scripts/benchmark.sh` (C++ vs
  Rust only).

- 2026-12-26: LoHuWiKa#080 (PRIMA) is not on `dev` (blocked). The "080-style reduced model" is
  replaced by a dense RC network (every node pair with R and C), the shape a reduced model has.

## Rejected approaches

- Reference of the diode circuits by prototype trapezoid at tstep/64 with Richardson: the
  diode-capacitor loops are stiff (time constant below 1 ns), trapezoid rings, Richardson
  correction 0.1 V. Replaced by a tight engine run.
- Reference jumps by `ExactStepper` with 32 squarings: squaring loses digits (`M` near `I`),
  error floor 5e-7. Fixed: sub-step near 1e-3 / rate, two maps (m, m+1) extrapolated.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-core --test golden --test linexact` | `test result: ok. 4 passed`, `test result: ok. 13 passed` |
| same with `I + W` mutation, `golden_cases_with_linexact` | `test result: FAILED. 0 passed; 1 failed` (4 cases) |
| `cargo test --release --locked -p lohuwika-cli --test linexact` | `test result: ok. 2 passed` |

## Test changes

None.

## Open problems
