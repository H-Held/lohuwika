# Conformance vectors

Test cases for [DRAFT.md](../DRAFT.md), one JSON object per line. Any
implementation of the protocol (engine, endpoint) may run them. LoHuWiKa checks
them with reference checkers in `crates/lohuwika-cli/tests/protocol_draft.rs` and
`protocol_pin_modes.rs`.

- [power.jsonl](power.jsonl): capability and message `power`
  ([DRAFT 9.14](../DRAFT.md#914-power)).
- [analog.jsonl](analog.jsonl): capability and pin mode `dac`, message `analog`
  ([DRAFT 9.15](../DRAFT.md#915-analog)).
- [touch.jsonl](touch.jsonl): capability and pin mode `touch`
  ([DRAFT 6](../DRAFT.md#6-pin-map)).

Fields of a line:

| Field | Kinds | Meaning |
|---|---|---|
| `case` | all | unique name of the case |
| `kind` | all | `handshake` or `message` |
| `engine`, `endpoint` | `handshake` | `capabilities` of the two `hello` messages |
| `agreed` | both | `handshake`: expected agreed capabilities, sorted; `message`: agreed capabilities of the session |
| `state` | `message` | state of the receiver when the message arrives ([DRAFT 8](../DRAFT.md#8-states)) |
| `receiver` | `message` | `engine` or `endpoint`; without it `engine` |
| `pins` | `message` | mode of every mapped pin; the target is `scripted`. Without it the message has no pin |
| `t_acc`, `until` | `message` | accepted time and end of the granted horizon, ps |
| `message` | `message` | the message as received |
| `expect` | `message` | `"accept"`, or `{"code", "text"}` of the `bye` the receiver sends |
