# 362 - Summary

- Result: `.board "<file>" coupling=on` gives every pair of used coils its mutual inductance as a coupling factor, with the sign of `from` and `to`. `off` is the default and changes no byte.
- Merged into: dev. Version impact: Y.
- Last complete progress: commit `44f84793`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | the couplings are `K` elements of the flat netlist (`k#1` and on) | the import, `--mc`, `--cache` and `robust` know them already (#331) |
| 2026-12-31 | the check uses the matrix of the coupling factors (smallest eigenvalue above 1e-9), the message names that of the inductances in H | coils of very different size; the ticket asks for H |
| 2026-12-31 | the same coil in two elements is E1552 with `coupling=on` | the same copper twice has k = 1 |
| 2026-12-31 | a typed inductance keeps k; the existing notice says it | ticket |
| 2026-12-31 | only coils, not the traces of `parasitics=` | R1 names coils |

## Tests

C1: ramp of 1 A/us, track over track: voltage of the open coil within 2 % of the formula of Grover. C2: other sign, same value. C3: same bytes, also of
the messages. C4: E1489 names the words, exit 1. C5: coaxial square coils at three distances -0.90, -0.40 and -0.29 %, another size -0.18 and -0.16 %. C6: 5 % more is rejected.
C7: ten tracks 0.5 mm apart, all nine voltages within 2 %. C8: k = 1.2 in the unit test, the same coil twice with exit 1 on the command line. R4: a weak pair stays when the matrix needs it.

7 planted faults, one at a time (sign lost, 5 % too much, `on` by default, no check of the matrix, weak pairs always out, faults replace the coil, stored values without
currents): each is found.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `44f84793` (Linux, local; one batch with 360, 362, 403, 404) | 4692 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no browser here; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI run 53027177833 at `44f84793` | Linux, Windows, cargo deny: success |

## Test changes

TC-362-1: the text of E1489 names the new option.

## Not verified, open points

- No measured coils. References are closed formulas.
- No eddy currents, no skin effect (out of scope).
