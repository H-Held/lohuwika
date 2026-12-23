# 229 - State machines in the engine

- Status: in-progress
- Difficulty: expert (event process next to the analog solution, breakpoints with 1 ns accuracy)
- Task: LIB-02
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/229-state-machines-in-engine
- Merge into: dev
- Needs: 011 (load branches and curves on `dev`)
- Related: 012, 230, LoHuWiKa#008 (same transient loop)
- Decision: none
- Version impact: Y

## Goal

Parts with a state machine run and pass their reference tests. Relay, servo,
button, battery protection and fuses need this.

## Requirements

Split from 011 on 2026-12-21. Numbers of requirements and checks as in 011.

- R3: State machine ([SPEC.md](../../library/SPEC.md) section 11) as event
  process: inputs with hysteresis (`high`/`low`), `rising()`/`falling()`
  events, `after` timeouts, `when` conditions checked at every accepted step,
  `on_enter`/`on_exit` actions, variables, `values` per state.
- R4: Threshold crossings and `after` timeouts are time-step breakpoints. The
  state change lands within 1 ns of the true crossing/timeout, independent of
  the maximum step (tested with max step 1 ms).
- R8: Part state is visible: state-machine state index, variables and branch
  values are columns `s(<instance>.<name>)` (state: `s(<instance>.state)`,
  index in order of `[[model.state_machine.states]]`, starting at 0).

## Edge cases and errors

- State not reachable: existing E0101 with its text (`part/state.rs`).
- E0234 `state machine '<m>': transition loop without time advance (>1000 transitions at t=<t>)`. Range E0230 to E0259 shared with 011 and 230.
- No silent skip: the `SKIP` lines for parts with a state machine are gone.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/transient.rs`: breakpoints and event hook.
- `crates/lohuwika-core/src/`: module state machine. `docs/` explain text E0234, `CHANGELOG.md`, `docs/TASKS.md` row LIB-02.

## Out of scope

- Noise (230), stimulus modes (012), new parts, change of the `SPEC.md` format.

## Decisions and assumptions

- 2026-12-21: split from 011 (Henry: his AI decides which tickets to split).
- 2026-12-03: state column names as R8 (assumed).
- 2026-12-03: loop limit of 1000 transitions per time point (assumed).
