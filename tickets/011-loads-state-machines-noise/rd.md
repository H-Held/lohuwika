# 011 - Loads, state machines and noise sources in the engine

- Status: ready
- Difficulty: expert (event-driven process next to the analog solution, breakpoints with 1 ns accuracy, seeded noise)
- Task: LIB-02
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/011-loads-state-machines-noise
- Merge into: dev
- Needs: none (010 done)
- Related: LoHuWiKa#008 (same transient loop), LoHuWiKa#012
- Decision: none
- Version impact: Y

## Goal

Parts of kind `load` (fan, LED strip, custom load, relay/servo/motor parts that
use branches or state machines) and `noise_source` cannot run yet. After this
ticket they run and pass their reference tests. Motors, relays, buttons and
batteries (014-017) need state machines and breakpoints.

## Requirements

- R1: Load branches ([SPEC.md](../../library/SPEC.md) section 10): `quantity`
  `current`, `resistance`, `power`; `mode` `fixed`, `curve`, `formula`,
  `state_machine`. Current flows from the first node into the load.
- R2: `quantity = "power"`: `I = P / V` above `v_min`, resistor `v_min^2 / P`
  below (default `v_min` 0.5 V). Newton converges from a 0 V start.
- R3: State machine ([SPEC.md](../../library/SPEC.md) section 11) as event
  process: inputs with hysteresis (`high`/`low`), `rising()`/`falling()`
  events, `after` timeouts, `when` conditions checked at every accepted step,
  `on_enter`/`on_exit` actions, variables, `values` per state.
- R4: Threshold crossings and `after` timeouts are time-step breakpoints. The
  state change lands within 1 ns of the true crossing/timeout, independent of
  the maximum step (tested with max step 1 ms).
- R5: Noise sources: time series generated before the run from `seed` (integer
  in `[model.noise]`) and parameters, applied as independent source with breakpoints. Same seed gives
  the same series bit for bit; different seed gives a different series.
- R6: Curves from CSV ([SPEC.md](../../library/SPEC.md) section 13) with the
  declared interpolation.
- R7: `lohuwika library-test` runs the reference tests of all `load` and
  `noise_source` parts; the `SKIP` lines and E0208 of LoHuWiKa#010 are gone.
  Every part in `library/parts` passes, tolerances unchanged.
- R8: Part state is visible: state-machine state index, variables and branch
  values are columns `s(<instance>.<name>)` (state: `s(<instance>.state)`,
  index in order of `[[model.state_machine.states]]`, starting at 0).

## Edge cases and errors

Codes E0230-E0259 reserved for this ticket (assumed). Text format as in LoHuWiKa#010.

- Curve x not strictly increasing: existing E0092 with its text (`crates/lohuwika-libformat/src/csv.rs`).
- State not reachable: existing E0101 with its text (`part/state.rs`).
- E0232 `noise source '<n>': seed required` (noise type `white`, `pink` or `burst` without `seed` in `[model.noise]`).
- Curve file missing: existing E0090 with its text (`part/checker.rs`).
- E0234 `state machine '<m>': transition loop without time advance (>1000 transitions at t=<t>)`.
- No silent skip of any part kind.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/transient.rs`: breakpoints and event hook (merge order with 008: whoever is second rebases).
- `crates/lohuwika-core/src/` new modules: loads, state machine, noise, curves.
- `crates/lohuwika-cli/`: no new option; `library-test` extended.
- `docs/` explain texts E0232, E0234, `CHANGELOG.md`, `docs/TASKS.md` row LIB-02.

## Out of scope

- Stimulus modes and measurement files (LoHuWiKa#012).
- Field sources (LIB-07), new parts (014-017).
- Change of `SPEC.md` format.

## Decisions and assumptions

- 2026-12-21: E0230, E0231, E0233 dropped: `library/SPEC.md` has E0092, E0101, E0090 for the same cases.
- 2026-12-03: `Needs` is 010 only; LIB-02 in TASKS.md says `LIB-01` too (same thing).
- 2026-12-03: state column names as R8 (assumed).
- 2026-12-03: loop limit of 1000 transitions per time point (assumed).
- 2026-12-21: `seed` is a literal integer in `[model.noise]` (no instance parameter; `generic_noise_ripple` is periodic and has none). Seed tests use test parts (assumed).
- 2026-12-21: C3 uses a PWL ramp: `.dc` is LoHuWiKa#064 and not needed here.
