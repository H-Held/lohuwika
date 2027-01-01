# 211 - Summary

- Result: 27 tests check the solver against maths and physics: Tellegen, KCL, LC energy,
  superposition, impedance scaling, convergence order, manufactured solution. 25 pass, 2 KCL
  tests are ignored (LoHuWiKa#245). No engine bug found. No engine change.
- Merged into: dev
- Version impact: none
- Last complete progress: commit `984dc91`, `tickets/211-physics-invariant-tests/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | Branch currents via 0 V meters at every device terminal | currents from the solver, not from device models |
| 2026-12-22 | Terminal potentials instead of branch voltages in Tellegen | same theorem, works for every device with more than 2 pins |
| 2026-12-22 | R7 bound uses the decay of the RC node (R C, not the stop time) | tighter; before, backward Euler hid a 1 % source error (C14) |
| 2026-12-22 | `kcl_diode_bridge`, `kcl_ideal_switch` ignored, limit unchanged | residual is double rounding (0.2 to 2.4 · eps · G · v); looser limit needs Henry: [decision](../../../decisions/closed/2026-12-22-245-kcl-limit.md) |
| 2026-12-22 | R3 energy reference is the first step, start step checked against its exact factor | the engine starts every trapezoid run with one backward-Euler step |
| 2026-12-22 | `lohuwika-spice` as dev-dependency of `lohuwika-core` | builds the library part `generic_opamp`; workspace crate, no new package |

## Rejected approaches

- KCL limit with a rounding term now: loosens an acceptance limit without Henry's decision.
- Other circuits without rounding trouble: would hide the finding.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-core --release --locked --test invariants` | `22 passed; 0 failed; 2 ignored` |
| `cargo test -p lohuwika-core --release --locked --test mms` | `3 passed; 0 failed; 0 ignored` |
| `cargo test --workspace --release --locked --no-fail-fast` | 1803 passed, 21 failed, 16 ignored |
| - 17 of the 21: `package`, doc tests of cli and spice | `/tmp` full (quota). Again with `TMPDIR` on disk: 8, 2 and 34 passed, 0 failed |
| - 4 of the 21: `lohuwika-layout --test field` (c1, c4, c5, c6) | `no headless browser` here. Pass in CI (Linux) |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |

Time per test (release, median of 3): at most 0.034 s, limit 2 s.
CI on `984dc91` (all code of this ticket): pass on Linux (with browser tests), Windows, cargo deny.

## Test changes

None. New tests only.

## Not verified, open points

- LoHuWiKa#245: KCL limit, waits for Henry.
- KCL of `generic_opamp` at ground and over its pins: current to the inner ground not observable
  (`tests/oracle/README.md`).
- No R1/R2 circuit with PMOS.
