# 016 - Summary

- Result: five battery parts (`generic_battery_li_nmc`, `_li_lfp`, `_lead_acid`, `_nimh`, `_primary_alkaline`): packs with
  state of charge, two RC pairs, charge and discharge limits, features `protection` and `temperature`, 15 signals.
  Values and curves are synthetic. Docs: [docs/api/library.md](../../../docs/api/library.md#batteries).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/016-sources-lab-battery-solar-wind/PROGRESS.md` on the ticket branch, the
  commit before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | format 0.2, `skip_list_is_valid` not touched | drives need 0.2; the guard counts fixtures of `library/tests`, not parts |
| 2026-12-23 | `library.toml` has the pattern `parts/sources/*.toml` | new folder; 235 to 237 need the same line |
| 2026-12-23 | kind `load` with the branch `i_soc` | only this kind has a state machine; one more result column |
| 2026-12-23 | an empty cell holds back its voltage, softly over the last 0.1 % (`soc_knee`) | `v_term` goes to 0 V, `ocv` keeps the curve (C16, C19) |
| 2026-12-23 | a full cell takes once more its open-circuit voltage against a charge current | the ticket gives no number; else a current source has no limit |
| 2026-12-23 | violation signals are inputs of the state machine, hysteresis 1e-5 | exact in time; a comparison in a signal made the solver chatter |
| 2026-12-23 | over- and undervoltage count before the switch of `protection` | an open pack would see its load and never close |
| 2026-12-23 | alkaline without `i_charge_max_c` and `eta_charge`, with `r0_rise` | they would have no effect; `r0_rise` is the 2 of R10 |
| 2026-12-23 | RC pairs stand on ground, `r0` is a current that depends on the voltage | in the chain, rounding at 5 ps steps gave millivolts; Newton jumped at the ends of the charge |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test sources` (all checks, profile against an own Runge-Kutta run, energy balance) | 29 passed; 0 failed |
| `lohuwika library-test library` | 85 passed, 0 failed |
| `lohuwika-libcheck check --deny-warnings library/` | 49 files: 0 errors, 0 warnings |
| 30 minutes of discharge, `.tran 1 1800` | median of 5: 93 ms |
| `speed_medium`: C3, 198 runs | 18 to 23 s on a busy machine |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2933 passed 0 failed 17 ignored (batch of 282 280 236 014 016) |

## Test changes

None.

## Not verified, open points

- **C2 is not met as written:** `lohuwika-libcheck` has no rule for a missing `# Source:` line in a curve and exits with 0.
  The ticket allows no new code. The tests C1 and C2 check the shipped curves themselves. A rule in the validator needs an
  own ticket.
- The unit list has no Ah, Wh or percent per month: these values have the unit `1` or `%`, the description says it.
- `peukert_k` above 1 gives more than the capacity below C/20, as the formula of the ticket says.
- These parts always use the general solver, because of the state machine.
- Not checked against a real cell; the values are round numbers of the authors.
- `cargo deny` was not run; there is no new dependency. Windows: only by CI.
