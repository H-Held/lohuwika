# 081 - Summary

- Result: measured first, R2 met, phase 2 built for circuits that are linear as a whole.
  `.options linexact=1` steps such a circuit with the exact map of each step (`exp` of the
  augmented state matrix, Padé (13, 13) with scaling and squaring, new
  `lohuwika_math::expm`). Other circuits run on the normal solver with
  `linexact: circuit not eligible: <reason>` as the first warning line, bit-identical result.
- Numbers (report [docs/design/081-exact-steps.md](../../../docs/design/081-exact-steps.md)):
  at the error of the engine default, lc7 -83 % (prototype) / -60 % (linexact), dense30 -85 %
  / -68 %; rc_ladder_100 +126 % / +445 %; buck and mixed30 not reached by the prototype.
- Merged into: dev
- Not verified: Windows and macOS builds (CI); the field browser tests (no headless Chromium here).
- Version impact: Y
- Last complete progress: commit `0e72b114`, `tickets/081-exact-linear-steps/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | Port coupling to nonlinear parts not built (R3 in part); circuits with a nonlinear part fall back | prototype: coupled exact steps have the same error as trapezoid steps on buck and mixed30 at every step size, so no gain; the transient solver is changed by other tickets now |
| 2026-12-26 | dense30 (dense RC network) replaces the "080-style reduced model" | LoHuWiKa#080 is not on `dev`; a reduced model has this shape |
| 2026-12-26 | State `q = (C x)_S` with a consistency matrix, not `ExactStepper` | `ExactStepper` (Padé (1, 1), squarings from a rate bound) gave wrong coupled-inductor results: the bound missed the fast mode, many squarings lose digits |
| 2026-12-26 | Notice is a warning line, part name `circuit` | whole circuits only; text as in the ticket |
| 2026-12-26 | C7 limit: `reltol |x| + abstol` + error bound of the golden run (TESTING.md "Exact solutions"), derivatives from a 16 times finer exact run | the golden data has the method error; a fixed number would be a chosen limit |
| 2026-12-26 | Benchmark by the example `exact_steps`, not `scripts/benchmark.sh` | the script compares C++ and Rust only |

## Rejected approaches

- Reference of the diode circuits by trapezoid at tstep/64 with Richardson: stiff loops ring,
  correction 0.1 V. Replaced by a tight engine run.
- Reference jumps by `ExactStepper` with 32 squarings: error floor 5e-7. Sub-step near
  1e-3 over the rate, two maps extrapolated.
- First linexact on `ExactStepper` with a row-sum rate bound: see decisions.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast -j 4` on `04500110` (merge with `dev`) | 3671 passed, 4 failed, 21 ignored; the 4 failures are the known `lohuwika-layout --test field` browser tests (no headless Chromium, accepted by Dennis) |
| `cargo test --release --locked -p lohuwika-core --test golden --test linexact` | `test result: ok. 4 passed`, `test result: ok. 14 passed` |
| C8: `expm` replaced by `I + W`, `golden_cases_with_linexact` | `test result: FAILED. 0 passed; 1 failed` (sim_rc_adaptive, solver_rl_probe, solver_initial_voltage, trace_driver) |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check` | clean |
| C2: `exact_steps lc7 15`, 5 times | engine 1.521 ms (+2.7 %), linexact 0.583 ms (-0.3 %) against the report |

New tests: `lohuwika-core/tests/linexact.rs` (14, also a charge element of LoHuWiKa#216 as not eligible), `golden.rs::golden_cases_with_linexact`,
`lohuwika-spice/tests/spice_import.rs` (2), `lohuwika-cli/tests/linexact.rs` (2), `expm` unit
tests (4) and doc test. TEST_PAIRS row `.options linexact`.

## Test changes

None. `golden.rs`: `run` takes `&mut Circuit` and has a mode switch for the new test; the old
cases run unchanged (`Mode::Normal`).

## Open points

- Port coupling (see decisions); a new ticket only with a circuit where the linear part
  dominates the time, measured first.
- linexact is dense: slow on long sparse ladders; a sparse or Krylov `exp(A h) v` would help.
- No cleanup ticket created: cleanup 329 is open on `dev`.
