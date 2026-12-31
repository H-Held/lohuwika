# 328 - Summary

- Result: `l_vs_current` of a `coupled` part counts in all analyses. The warning "coupled inductances are constant" is gone.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `e07c328a`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | each winding has a leakage flux, both have one common flux; `Circuit::couple_saturating` | no coupling from -1 to 1 makes energy |
| 2026-12-31 | the table is that of the first winding with the other one open; winding 2 has `sqrt(L2 / L1)` turns | same ampere-turns |
| 2026-12-31 | `|k| = 1` works in the Rust API; the library still refuses it (E1371) | open decision of 369 |

## Tests

- `coupled_saturation` (core), `coupled_inductor` and `inductor_tables` (cli), one item in the `.hb` tests, one in `reduce`.
- The new netlist tests fail with the old `lohuwika-spice` (seen).
- A part without a table and a `K` line: old and new program give the same bytes in 5 runs (`.tran` trapezoid, gear, `uic`; `.ac`; `.op`).
- Not compared with a measured part or another simulator.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `e07c328a` (Linux, local; one batch with 328, 378, 108, 382) | 4574 passed; 4 failed; 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52903834073 at `e07c328a` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

## Open points

- Rust API only: with a coupling of -1 or 0 a notice about the end of the table can name a winding without leakage flux. Results are right.

## Test changes

TC-328-1 to TC-328-3, see `docs/TEST_CHANGES.md`: old tests expected the warning or constant inductance. They fail with the new code (seen).
