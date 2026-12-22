# 211 - Physics invariant tests and manufactured solutions - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `cargo test -p lohuwika-core --release --test invariants tellegen` | all ≥ 6 circuits pass |
| C2 | R1, R9 | negative | `cargo test -p lohuwika-core --release --test invariants tellegen_detects_flipped_current` | test passes because checker returns error starting `TELLEGEN:` with t, branch, value, limit |
| C3 | R2 | positive | `... --test invariants kcl` | pass |
| C4 | R2, R9 | negative | `... --test invariants kcl_detects_flipped_current` | checker error starts `KCL:` |
| C5 | R3 | positive | `... --test invariants lc_energy` | trapezoidal drift ≤ 1e-6 over 100 periods; BE strictly decreasing |
| C6 | R3 | negative | `... --test invariants lc_energy_detects_gain` | checker rejects a series with +1e-5 energy gain, text starts `ENERGY:` |
| C7 | R4 | positive | `... --test invariants superposition` | pass |
| C8 | R4 | negative | `... --test invariants superposition_detects_offset` | checker rejects added 1e-6 V offset, `SUPERPOSITION:` |
| C9 | R5 | positive | `... --test invariants scaling` | pass for k = 10 and 1e3 |
| C10 | R5 | negative | `... --test invariants scaling_detects_wrong_current` | checker rejects current not divided by k, `SCALING:` |
| C11 | R6 | positive | `... --test invariants convergence_order` | trapezoidal 2 ± 0.3, BE 1 ± 0.3 |
| C12 | R6 | negative | `... --test invariants convergence_detects_first_order` | checker rejects a first-order error series as trapezoidal, `ORDER:` |
| C13 | R7 | positive | `cargo test -p lohuwika-core --release --test mms` | pass |
| C14 | R7 | negative | `... --test mms mms_detects_wrong_source` | source with 1 % error fails with `MMS:` |
| C15 | R8 | positive | `ls crates/lohuwika-core/tests/oracle/` | formulas, circuits, `README.md` with device list |
| C16 | R8 | negative | grep test files for numeric limits | no tolerance literal outside `tests/oracle/` |
| C17 | R10 | positive | release, median of 3 per test | each ≤ 2 s |
| C18 | R10 | negative | same | no test > 2 s without `speed_medium` module |
| C19 | R11 | positive | `docs/TESTING.md` | section lists R1–R7 and rule |
| C20 | R11 | negative | doc link test with broken link in temp copy | fails |
| C21 | R9 | positive | messages of the `*_detects_*` tests | one line each with invariant, circuit, `t=`, `node=` or `branch=`, `value=`, `limit=` |

## Required tests

- All fast tests.

## Done when

- All checks pass. A real invariant failure found in the engine is a new bug ticket, test kept red behind `#[ignore = "bug LoHuWiKa#NNN: ..."]` with that ticket, recorded as test change.
