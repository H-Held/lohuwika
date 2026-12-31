# 387 - Summary

- Result: `generic_motor_dc +brush_drop`: the pin currents of `a` and `b` are equal; before, 8.6e-4 A of 0.211 A were missing.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `a942fa88`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | `Bbrush` is a voltage source; a net of its own solves the curve of the brushes for the current of the winding | the equations are the same, but the rest of the solver is some nV and no current |

## Tests

`t387_c1_both_pin_currents_are_equal` fails with the old part. Output without `+brush_drop` has the same bytes. Reference test `brush_drop` passes unchanged.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `a942fa88` (Linux, local; one batch with 385, 386, 387, 388) | 4610 passed, 4 failed (browser), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52937338573 at `a942fa88` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

Known: a motor that runs away (`t_load` of 10 kN m, back-EMF of 1e8 V) still misses 0.1 mA in the operating point, from the 1 pS of the solver at each node.

## Test changes

- TC-387-1: `dc_motor_rules` allows 1 nA instead of 1 mA between the pins, with two terms for a motor that runs away.
