# 212 - Generic models with exact target values - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `cargo test -p lohuwika-cli --release --test generic_targets opamp_inverting_dc` | pass for all sets |
| C2 | R1, R7 | negative | `... opamp_target_detects_wrong_gain` | checker rejects result × 1.001, text starts `TARGET: generic_opamp:` |
| C3 | R2 | positive | `... opamp_buffer_step` | pass, ≥ 200 points |
| C4 | R2 | negative | `... opamp_step_detects_wrong_tau` | τ × 1.01 rejected, `TARGET:` line |
| C5 | R3 | positive | `... opamp_rail_limit` | out = rail − headroom ≤ 1e-12 V |
| C6 | R3 | negative | `... opamp_rail_detects_missing_headroom` | out = rail rejected |
| C7 | R4 | positive | `... opamp_parameter_sets` | 3 sets pass |
| C8 | R4 | negative | `... opamp_unknown_override` | existing error code and text, exit code unchanged |
| C9 | R5 | positive | `... other_generic_parts` | ≥ 3 parts pass, listed in README |
| C10 | R5 | negative | `... other_parts_detect_wrong_target` | wrong target rejected |
| C11 | R6 | positive | release, median of 3 | each test ≤ 2 s |
| C12 | R6 | negative | grep test file | no target number literal outside `tests/oracle/` |
| C13 | R7 | positive | message of C2 | line has part, case, `param=`, `t=`, `want=`, `got=`, `limit=` |

## Required tests

- All fast tests.

## Done when

- All checks pass. Mismatch found: bug ticket, test `#[ignore = "bug LoHuWiKa#NNN: ..."]`, recorded as test change.
