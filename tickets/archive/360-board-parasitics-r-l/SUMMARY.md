# 360 - Summary

- Result: `.board "<file>" parasitics=off|selected|full` puts the resistance and partial inductance of the traces into the simulation. Each part
  is at its own pad. A table before the run names every net. `off` is the default and changes no byte.
- Merged into: dev. Version impact: Y.
- Last complete progress: commit `44f84793`, `tickets/360-board-parasitics-r-l/PROGRESS.md`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | an element is the part with its name, or with the name behind its first letter; pins and pads match through the net | netlists have `XU1` for U1, and their pin order is not that of the pads |
| 2026-12-31 | an element without a part on the board leaves its net ideal, with a warning; a source needs a subcircuit named as the connector | R6; no guess where a source is connected |
| 2026-12-31 | all pads of a part on one net are one point | the netlist has one pin for them |
| 2026-12-31 | the cells of a track get the conductivity of its drawn width | on the default grid a track of 0.5 mm had 17 % too little resistance |
| 2026-12-31 | a loop becomes the nearest tree; the table names the error above 2 % | the ticket asks for a tree |
| 2026-12-31 | copper of a net with a used `coil=` stays ideal | it would count twice |
| 2026-12-31 | traces have no tolerance and no faults in `robust` | they are no parts |
| 2026-12-31 | E1550 only with `selected` and `full` | `off` stays byte-identical |

## Rejected approaches

- A finer grid instead of the correction of the width: the time and the limits of E1484 do not allow it for a whole board.

## Tests

C1: 47.94 mOhm and 57.32 nH, 0.00 % and 0.02 % from the formulas. C2: E1489 names the words, exit 1. C3: 153 netlists of the repository, program before and after, with
and without `parasitics=off`: same bytes and exit codes; the netlists of the command line tests and the coil example also in the test suite. C4: `full` differs. C5: at most 0.77 % from the hand
calculation. C6: 47.10 mV for 47.46 mV at the other pad (0.77 %). C7: one R and one L, 0.01 % from 20 coupled pieces at 1 MHz. C8 to C13 as asked.
Resistance on the default grid of 0.1 mm for 4 widths and 3 directions: at most 0.5 % off.

15 planted faults, among them no correction of the width, 3 % more inductance, parts on the node of the net, `off` that solves the traces, no warning for a missing part.
The tests found 14; `selected` that takes every net was missed. The new test `only_the_selected_nets_have_values` finds it.

Affected tests at `b5aabd09` without two lines of docs: 1395 passed. Failed: only the 4 tests of `lohuwika-layout --test field` that need a browser.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `44f84793` (Linux, local; one batch with 360, 362, 403, 404) | 4692 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no browser here; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI run 53027177833 at `44f84793` | Linux, Windows, cargo deny: success |

## Test changes

TC-360-1: the text of E1489 for a wrong `.board` line names the new option.
TC-360-2: `c18_no_new_code_reuses_an_old_one` counts only E1500 to E1548 on other pages than `project.md`; E1550 and E1552 come from the tickets.

## Not verified, open points

- The tools `dc` and `coil` keep their width in cells: draft ticket 405.
- No comparison with a measured board or another field solver. References are closed formulas and a chain of 20 coupled pieces.
- No coupling between branches (362), no capacitance (361), no skin effect.
