# 030 - Periodic steady state by shooting - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). Circuits `buck.cir`, `dc.cir`, `growing.cir` from `crates/lohuwika-cli/tests/data/shooting/` (R6, made by this ticket).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1,R2 | positive | `lohuwika run --shoot 1e-5 buck.cir` | exit 0; residual <= 1 |
| C2 | R1 | negative | `--shoot 0` | `error[E0362]: shooting: period must be > 0`, exit 2 |
| C3 | R1 | negative | `--shoot auto buck.cir` | rejected as invalid number for `--shoot` (usage error of the CLI, exit 2, no CSV); no E0361 in this ticket |
| C4 | R2 | negative | `--shoot-iter 1` on `buck.cir` | `error[E0360]: shooting: no convergence after 1 iterations, residual ...` |
| C5 | R2 | positive | `dc.cir` | converges in <= 2 iterations |
| C6 | R3 | positive | First period `[0, 10 us]` of the shooting CSV against the last period of a long transient of `buck.cir` with `.tran 0.1u 20m` (settled, see rd.md "Feasibility test") | first line is `# shooting: ...`, time starts at 0; at 20 sample points at equal phase within `reltol` 1e-3 / `abstol` 1e-6 |
| C7 | R3 | negative | `growing.cir` (no periodic solution) | `E0360` or `E0363`, exit 1, no CSV |
| C8 | R4 | positive | API test | `phi` is n x n, `phi * dx` matches finite-difference response within 1e-3 relative |
| C9 | R4 | negative | API with period 0 | `E0362` |
| C10 | R5 | positive | Runtime vs long transient | recorded in `SUMMARY.md`; shooting wall time <= long run time |
| C11 | R5 | negative | Period 10 % wrong (1.1e-5) | residual reported > tolerance or `E0360`; no silent success |
| C12 | R6 | positive | `lohuwika run` without `--shoot` on `buck.cir` and `dc.cir` | exit 0 each; `buck.cir` identical to `examples/buck-12v-to-5v/circuit.cir` (`git diff --no-index` empty) |
| C13 | R6 | negative | `git diff --name-only origin/dev...HEAD` | no path under `crates/lohuwika-cli/tests/data/steady/` |

## Required tests

- `shoot030_c01` ... `shoot030_c13` in `crates/lohuwika-cli/tests/shooting.rs`; golden tests.

## Done when

- All checks pass; fmt, clippy, deny, libcheck commands pass. E-codes explained and tested.
