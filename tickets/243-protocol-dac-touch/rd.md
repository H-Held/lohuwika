# 243 - Protocol: analog outputs (DAC) and touch inputs

- Status: in-progress
- Difficulty: hard (two pin modes over protocol, session, engine)
- Task: SIL-01
- Requested by: emu#074
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/243-protocol-dac-touch
- Merge into: dev
- Needs: none
- Related: emu#074 (waits for this), 043 (`adc`), 097 (`power`, same way to extend)
- Decision: none
- Version impact: Y

## Goal

Firmware with DAC or touch pins can be coupled to the circuit. Today the
protocol has no message for it ([DRAFT.md](../../docs/protocol/DRAFT.md) section 12).

## Requirements

- R1: Capability `dac`, pin mode `dac`, message `analog`, endpoint to engine,
  output event like `edge`: `t` (uint, ps), `pin` (text), `on` (bool), `volts`
  (float, required when `on` is true, else not allowed). `on` false: output off,
  high impedance.
- R2: Engine: `dac` pin is a source with `r_out` that holds `volts` from `t` until the
  next `analog`; off means no current. Starts off. Change is a ramp of `t_edge`.
- R3: Capability `touch`, pin mode `touch`: the engine sends `edge` (1 touched, 0
  released) from the net voltage with thresholds, like mode `in`. No `edge` yet:
  untouched.
- R4: Config `[[endpoint.pin]]`: `mode = "dac"` needs `r_out`, `t_edge` optional;
  `mode = "touch"` needs `threshold_low` and `threshold_high`.
- R5: Additive: protocol version stays `0`. Without the capabilities nothing
  changes. Row in section 13, DAC line removed from section 12.
- R6: Events file has `analog` rows. Conformance vectors `analog.jsonl` and
  `touch.jsonl`.

## Edge cases and errors

- `analog` without agreed capability `dac`: `P0009`. On a pin of another mode:
  `P0010`. `volts` missing with `on` true, or present with `on` false: `P0004`.
- `volts` not finite: `P0010`.
- Pin mapped as `dac` or `touch` and capability not agreed: error before the run
  that names pin and capability.
- Config key not allowed for the mode: existing `E1027`.

## Affected areas

- `docs/protocol/DRAFT.md`, `docs/protocol/conformance/`, `docs/api/cosim.md`,
  `crates/lohuwika-cosim/` (`protocol.rs`, `config.rs`, `pins.rs`, `run.rs`),
  `crates/lohuwika-core/` (pin driver with free voltage), `CHANGELOG.md`.

## Out of scope

- Device models of the ESP32 (emu#074). Raw touch counts: the endpoint chooses them.
- DAC with DMA or cosine generator as one message: many `analog` messages for now.

## Decisions and assumptions

- 2026-12-22: `volts`, not the DAC code: the endpoint knows resolution and supply,
  the engine needs neither (as `value` of `adc`) (assumed).
- 2026-12-22: touch reuses `edge` instead of a new message: a finger is on or off,
  and a source in the netlist can drive it (assumed).
