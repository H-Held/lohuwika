# 016 - Progress

Updated: 2026-12-23 08:30 UTC

## State

Done: five battery parts with curves, tests, docs. Not committed. C2 is not possible as written, see open problems.

## Next step

Review, full test run, merge.

## Decisions and assumptions

- 2026-12-23: format 0.2 (drives). `skip_list_is_valid` is not touched: it counts the fixtures in `library/tests`, not the parts.
- 2026-12-23: `library/library.toml` gets the pattern `parts/sources/*.toml`. Tickets 235 to 237 need the same line.
- 2026-12-23: kind `load`, because only this kind has a state machine. Its branch `i_soc` is the current into the
  charge; it is one more result column. The machine is there without `protection` too, so these parts always use the
  general solver.
- 2026-12-23: an empty cell holds back its open-circuit voltage, softly over the last 0.1 % of the charge (`soc_knee`). So
  `v_term` goes to 0 V while `ocv` keeps the value of the curve (C16 and C19 together).
- 2026-12-23: a full cell takes once more its open-circuit voltage against a charge current. The ticket gives no number; without
  a limit a current source would give an endless voltage.
- 2026-12-23: the violation signals are inputs of the state machine with a hysteresis of 1e-5 (C-rate or V per cell). A
  comparison in a signal made the solver chatter at a slow crossing.
- 2026-12-23: `overvoltage` and `undervoltage` count the voltage before the switch of `protection`. At the terminals an open
  pack would see its load and never close.
- 2026-12-23: the alkaline part has no `i_charge_max_c` and no `eta_charge`: it takes no charge, they would have no effect.
  It has `r0_rise` (2) for the factor of R10.
- 2026-12-23: extra parameters `soc_knee` and `leak_c` for the behaviour at the ends (R2: constants are parameters).
- 2026-12-23: `self_discharge` is in percent of the capacity per 30 days, independent of the state of charge.
- 2026-12-23: `t_protect` has no `feature` key: a transition cannot read a parameter of a disabled feature.
- 2026-12-23: alkaline voltage limits 0.8 V and 1.7 V, all resistances, capacitances and `r0_b` are round values of the authors.

## Rejected approaches

- State of charge as absolute value on a node: a run without operating point started at 0. Now the node holds the change.
- RC pairs in the chain of the cells: at time steps of 5 ps the rounding of 1000 F gave millivolts at the terminals and
  the search for the undervoltage never ended. They stand on ground now.
- End of charge as a voltage over the current (`limit`, `i / (i + leak)`): Newton jumped between both sides. Now the current
  is a function of the voltage.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test sources` | 29 passed; 0 failed |
| `cargo test --release -p lohuwika-cli` with `library_parts`, `test_pairs`, `docs_commands`, `site`, `package`, `state_machines`, `stimulus`, `loads`, `part_limits` | 169 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` | 0 failed |
| `lohuwika library-test library` | 85 passed, 0 failed |
| `lohuwika-libcheck check --deny-warnings library/` | 49 files: 0 errors, 0 warnings |
| 450 runs, 3 parts at a source of 0 to 2.5 times the voltage, 5 states of charge, 3 resistances | no error, no warning |
| clippy, whole workspace; fmt | clean |

`speed_medium`: C3, 198 runs, 18 to 23 s on a busy machine.

## Test changes

None.

## Open problems

- C2: `lohuwika-libcheck` has no rule for a missing `# Source:` line in a curve, it exits with 0. The ticket allows no new
  code. The tests C1 and C2 check the shipped files themselves.
- The unit list has no Ah, Wh and percent per month. These values have the unit `1` or `%`, the description says it.
