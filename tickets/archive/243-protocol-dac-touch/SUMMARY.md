# 243 - Summary

- Result: the co-simulation has the pin modes `dac` (the endpoint sets a voltage or switches the output
  off with the new message `analog`) and `touch` (the engine sends `edge` from thresholds). Protocol
  version stays `0`. Docs: [cosim.md](../../../docs/api/cosim.md#pins),
  [DRAFT.md](../../../docs/protocol/DRAFT.md#915-analog).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/243-protocol-dac-touch/PROGRESS.md` on the ticket branch, the commit
  before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the engine offers `dac` and `touch` only with such a pin in the config | every other run sends the same messages as before |
| 2026-12-23 | an endpoint lists the two modes only when the engine offers the capability | an older engine rejects unknown modes with `P0010`; emu#074 has to follow this |
| 2026-12-23 | off keeps 1e-12 S to ground | a net with only a transistor gate has no solution otherwise |
| 2026-12-23 | on and off change the conductance by equal factors in equal times, a voltage change is a linear ramp | with a linear conductance a net with high resistance jumps, a test with a diode failed |
| 2026-12-23 | a change inside a ramp goes on from the value there; the last `analog` of one time counts | no jump |
| 2026-12-23 | `volts` with `on` `false` is `unknown field 'volts' in 'analog'` | as `code` in a `bye` with `done` |
| 2026-12-23 | one net takes one `out` or `dac` pin (E1026) | same rule as for two `out` pins |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core` without medium and slow tests | 476 passed; 0 failed; 2 ignored (#245) |
| `cargo test --release -p lohuwika-cosim` | 35 passed; 0 failed (after TC-243-1) |
| `cargo test --release -p lohuwika-cli --test cosim_pin_modes --test protocol_pin_modes` | 22 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test cosim` | 69 passed; 0 failed; 1 ignored |
| `cargo test --release -p lohuwika-cli --test protocol_draft` | 8 passed; 0 failed (after TC-243-2) |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2684 passed 0 failed 17 ignored (batch of 267 243 079) |

## Test changes

- TC-243-1, `faults_name_line_and_key`: the message lists `dac` and `touch` (R4).
- TC-243-2, `c1_c13_draft_text_checks_find_faults`: 15 messages instead of 14 (R1).
- Both still find a wrong value. Recorded in docs/TEST_CHANGES.md.

## Not verified, open points

- Not run with lohuwika-emu: it has no `dac` and `touch` yet (emu#074). Tests use fake endpoints only.
- Medium and slow tests, Windows and macOS were not run by the ticket agent.
- A negative integer as `volts` (`-1`, not `-1.0`) gives `P0004`, although DRAFT section 4 accepts integer
  forms. Existing tests of the codec fix this behaviour.
- A pin that changes between DAC and digital output at run time is not covered.
