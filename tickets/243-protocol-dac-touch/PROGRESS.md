# 243 - Progress

Updated: 2026-12-23 04:30 UTC

## State

Code, tests and docs are done. 2 existing tests fail because they hold the old list and the old
message count. They are unchanged and need a test change, see [Test changes](#test-changes).

- Protocol: capabilities `dac` and `touch`, pin modes of the same name, message `analog`
  (DRAFT 5, 6, 9.15, 13; the DAC line in 12 is removed). Version stays `0`.
- Engine core: `Circuit::analog_driver`, `Transient::analog`, `AnalogSegment`.
- Co-simulation: config, session, run loop, `analog` rows in the events file.
- Vectors `analog.jsonl` (25 cases) and `touch.jsonl` (12 cases), run by two checkers.

## Next step

Coordinator: the test changes below, full run, merge.

## Decisions and assumptions

- 2026-12-23: The engine offers `dac` and `touch` only when the config has such a pin, as `power`. So
  the `hello` of every other run is the same as before.
- 2026-12-23: An endpoint lists the modes `dac` and `touch` in its `hello` only when the engine offers
  the capability. An engine from before this ticket rejects an unknown mode with `P0010`. emu#074
  has to follow this rule (DRAFT section 5).
- 2026-12-23: Off keeps 1e-12 S to ground (GMIN), as every open switch of the engine. Without it a net
  with only a transistor gate has no solution.
- 2026-12-23: On and off change the conductance by equal factors in equal times over `t_edge`. The
  voltage between two `on` values is a linear ramp. Reason: see rejected approaches.
- 2026-12-23: A change inside a ramp goes on from the value there. Of several `analog` at one time the
  last one counts.
- 2026-12-23: `volts` with `on` `false` gives `unknown field 'volts' in 'analog'`, as `code` in a `bye`
  with `done`. `volts` not finite gives `P0010` `must be finite`.
- 2026-12-23: Check order of `analog`: state, capability, fields, pin, time. This is the order of the
  other output events.
- 2026-12-23: `pinmap` sends `v_il` and `v_ih` for `touch` as for `in`.
- 2026-12-23: One net takes one `out` or `dac` pin (E1026).
- 2026-12-23: Finite `volts` whose current `volts / r_out` is not finite end the run with E1013
  (E0357 of the engine).

## Rejected approaches

- Linear ramp of the conductance: at a net with high resistance the voltage jumps at the start of the
  ramp. A test with a diode failed with `source-ramp interpolation tolerance not reached`.
- `Value::Float` for negative integers in the codec: existing tests in `value.rs` expect
  `Value::Other`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core` without `speed_medium`, `speed_slow` | 476 passed, 0 failed, 2 ignored (#245) |
| `cargo test --release -p lohuwika-cosim` | 34 passed, 1 failed (test change needed) |
| `cargo test --release -p lohuwika-cli --test cosim_pin_modes` | 18 passed, 0 failed |
| `... --test protocol_pin_modes` | 4 passed, 0 failed |
| `... --test cosim` | 69 passed, 0 failed, 1 ignored |
| `... --test protocol_draft` | 7 passed, 1 failed (test change needed) |
| `... --test protocol_endpoint_error --test protocol_uart --test esp32_power --test esp32s3_power --test test_pairs --test docs_commands` | 41 passed, 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |

## Test changes

Needed, not made:

- `crates/lohuwika-cosim/src/config.rs`, `faults_name_line_and_key`: expected text
  `'mode' must be 'out', 'in' or 'adc', got 'bidir'` becomes
  `'mode' must be 'out', 'in', 'adc', 'dac' or 'touch', got 'bidir'`. Reason: R4 adds two modes to the list.
- `crates/lohuwika-cli/tests/protocol_draft.rs`, `c1_c13_draft_text_checks_find_faults`: `14 messages` becomes
  `15 messages`, and `message count is not 14` becomes `message count is not 15`. Reason: R1 adds
  message 15. The test still finds a wrong count.

## Open problems

- A negative integer as `volts` (`-1` instead of `-1.0`) gives `P0004`. DRAFT section 4 accepts integer
  forms of a float. The codec maps negative integers to "wrong type".
- Not tested with lohuwika-emu: it has no `dac` and `touch` yet (emu#074).
