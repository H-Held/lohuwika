# 361 - Summary

- Result: `[parasitics] capacitance = "off"|"plane"|"full"`: the traces of `.board ... parasitics=` have their capacitance to planes and to
  parallel traces, from the stack-up and the electrostatic field of the cross-section. Default `off`: same bytes as before.
- Merged into: dev. Version impact: Y.
- Last complete progress: commit `bb2ee1be`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | own field solver (finite differences, graded grid, Cholesky) for every section, no closed formulas | one method for microstrip, stripline and neighbours; the formulas stay independent as check |
| 2026-12-31 | pads, vias, solder mask, coplanar zones and crossing traces have no capacitance (assumed) | the ticket asks for traces; written in the documentation |
| 2026-12-31 | each branch has half of its capacitance at each end; two branches a quarter between every two ends (assumed) | traces are much shorter than a wavelength |
| 2026-12-31 | copper without current belongs to the node it hangs on | a dead end is at the voltage of its start |

## Tests

New: `crates/lohuwika-layout/tests/capacitance.rs` (18), `crates/lohuwika-cli/tests/board_capacitance.rs` (4).

| Check | Measured |
|---|---|
| microstrip against Hammerstad and Jensen, stripline against Cohn (limit 5 %) | 0.1 % to 1.3 % |
| two parallel traces against boundary elements, `make_coupled_traces.py` (limit 10 %) | 2.7 % to 4.6 % |
| suite50, one and all cores, against the program before (first commit of the ticket) | same bytes, 100 of 100 |
| 150 traces of 100 mm over a plane with 5000 corners | 5.4 s without, 5.2 s with `full` |

An independent review found 8 faults in the first version (wide neighbours, half values under a wide trace, overlapping tracks, zero copper
thickness, slow cases, dead ends). All are fixed, each fault of the values has a test.

| Command | Result |
|---|---|
| all tests of the workspace at `bb2ee1be` (Linux, local) | 4738 passed, 35 ignored; 4 browser tests of `field` fail, no browser here |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check` | ok |
| CI 53057032941 at `bb2ee1be` | Linux, Windows, cargo deny: success |

Not checked: against a measured board or a commercial field solver; on Windows only by the CI.

## Test changes

TC-361-1, TC-361-2: new fields in boards and sources of tests, no expected value changed.
