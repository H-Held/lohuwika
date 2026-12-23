# LoHuWiKa co-simulation protocol: draft

> **Status: DRAFT.** Protocol version `0`. Fields, codes and rules may still
> change without a new version number. Henry decides before it becomes final
> (protocol version `1`). Ticket: LoHuWiKa#004, task SIL-00 in
> [TASKS.md](../TASKS.md).

Protocol between the LoHuWiKa engine and one firmware endpoint (emulator,
hardware adapter). Licence and purpose: [README.md](README.md).

Contents: [Terms](#1-terms) · [Transport](#2-transport) ·
[Framing](#3-framing) · [Data model](#4-data-model) ·
[Handshake](#5-handshake) · [Pin map](#6-pin-map) ·
[Time model](#7-time-model) · [States](#8-states) ·
[Messages](#9-messages) · [Errors](#10-errors) ·
[Worked examples](#11-worked-examples) · [Open points](#12-open-points) ·
[Draft changes](#13-draft-changes)

## 1. Terms

| Term | Meaning |
|---|---|
| engine | LoHuWiKa. Time master. Connects to the endpoint |
| endpoint | Firmware side: emulator (lohuwika-emu or other) or hardware adapter. Listens |
| target | One microcontroller model an endpoint can run, for example `scripted`, `atmega328p` |
| accepted time `t_acc` | Time up to which the endpoint has run and the engine has accepted. Starts at `0` |
| horizon | Interval `[t_acc, until]` granted by one `advance` |
| output event | `edge`, `pwm`, `pulses`, `uart`, `power` or `analog` sent by the endpoint |
| input | `edge` or `uart` sent by the engine |
| ps | picosecond, 10^-12 s |

Key words "must", "must not", "may" are binding.

## 2. Transport

The endpoint listens. The engine connects. One byte stream, full duplex.

| Transport | Address form | Platforms | Rule |
|---|---|---|---|
| TCP | `tcp:127.0.0.1:<port>` or `tcp:[::1]:<port>` | all | Loopback only. The endpoint must refuse to listen on any other address |
| Unix domain socket | `unix:<path>` | Linux, macOS | Stream socket. Not on Windows |
| Windows named pipe | `pipe:<name>`, opened as `\\.\pipe\<name>` | Windows only | Byte mode, duplex |

- Default: TCP. Who starts whom and which address is used is set outside the
  protocol (command line of the endpoint, for example
  `lohuwika-emu serve --listen <address>`).
- One client at a time. A second connection gets `bye` with `P0013` and is
  closed. The first connection is not affected.
- No TLS, no authentication. Loopback and local sockets only. Hardware adapters
  are reached through a local endpoint process.

## 3. Framing

The encoding is set outside the protocol, the same on both sides (for example
`lohuwika-emu serve --encoding cbor|json`). Default: CBOR. No switching during a
connection.

### 3.1 Length-prefixed CBOR (default)

```text
+----------------------------+----------------------------------+
| length: 4 bytes, unsigned, | payload: exactly `length` bytes, |
| big-endian (network order) | one CBOR data item (RFC 8949)    |
+----------------------------+----------------------------------+
```

- `length` counts the payload only, not the 4 header bytes.
- `length` must be 1 to 1 048 576. `0` is malformed (`P0004`). Over
  1 048 576 is oversized (`P0005`).
- Byte order of the header: big-endian. Example: payload of 300 bytes, header
  `00 00 01 2C`.
- The payload is one CBOR map (major type 5) with text keys. Definite lengths
  only. No tags. No trailing bytes after the data item.

### 3.2 JSON lines (debugging, readable tests)

- One message = one JSON object (RFC 8259) in UTF-8 on one line, ended by
  `\n` (0x0A). No `\n` inside the object. A `\r` before `\n` is allowed and
  ignored.
- Maximum line length: 1 048 576 bytes, without the ending `\n`. A reader that
  has read 1 048 577 bytes without `\n` stops reading and reports `P0005`.
- Empty line: malformed (`P0004`).
- Examples in this document are shown formatted over several lines. On the wire
  each is one line.

### 3.3 Timeouts

All times in milliseconds (ms). The side that waits detects the timeout.

| Name | Value | Starts | Ends |
|---|---|---|---|
| `T_HELLO` | 5000 ms, fixed | endpoint: connection accepted; engine: own `hello` sent | `hello` of the other side received |
| `T_FRAME` | 1000 ms, fixed | first byte of a frame received | last byte of that frame received |
| `T_REPLY` | `timeout_ms` from the engine `hello`, default 10 000 ms, range 100 to 3 600 000 ms | a reply is due (table below) | the next message of the other side received |
| `T_BYE` | 1000 ms, fixed | `bye` sent | other side closed the connection; otherwise close anyway |

A reply is due:

| Waiting side | After sending | Due | Timer restarts on |
|---|---|---|---|
| engine | `advance` | `stopped` | every message from the endpoint |
| endpoint | `sample` | `value` | - |
| engine | `checkpoint` | `checkpoint` | - |
| engine | `restore` | `restore` | - |

No timeout runs while nothing is due. Example: the endpoint waits in state
`idle` for the next `advance` as long as the engine computes. The engine owns
the endpoint process and ends it.

## 4. Data model

Both encodings carry the same data model. Every message is a map. Field
`type` names the message.

| Type in tables | JSON | CBOR |
|---|---|---|
| `text` | string | text string (major type 3), UTF-8, at most 256 bytes unless stated |
| `uint` | number without fraction and exponent | unsigned integer (major type 0) |
| `float` | number; an integer form like `3` is accepted | float64 (major type 7, additional info 27); decoders also accept integers |
| `bool` | `true`/`false` | simple values 20/21 |
| `list<X>` | array | array (major type 4) |
| `map` | object | map (major type 5) |

Rules for both encodings:

- Times are `uint` in ps, 0 to 9 223 372 036 854 775 807 (2^63 - 1, about
  106 days). Readers must parse them as exact integers, never as float.
- Voltages are `float` in volts (V). NaN and infinity are not allowed.
- All fields marked required must be present. Fields not listed for a message
  are not allowed: `P0004` (unknown field). Strict on purpose: every change
  raises the protocol version.
- Field order is free. Examples put `type` first.

## 5. Handshake

1. The engine connects and sends `hello` (role `engine`).
2. The endpoint answers with `hello` (role `endpoint`) or with `bye` and an
   error.
3. Version choice: the highest version in both ranges
   `[engine.protocol.min, engine.protocol.max]` and
   `[endpoint.protocol.min, endpoint.protocol.max]`. The endpoint computes it
   and puts it into `selected`. The engine checks it.
4. No common version: the endpoint sends `bye` with `P0001`, both ranges in the
   text (rule of [VERSIONING.md](../VERSIONING.md)), and closes. If the engine
   finds no common version in the endpoint's `hello` (wrong endpoint), the
   engine sends the same error.
5. Agreed capabilities: intersection of both `capabilities` lists. A message
   that needs a capability outside the intersection gives `P0009`.
6. The endpoint lists its targets. The engine chooses one in `pinmap`.

Capabilities in protocol version 0:

| Capability | Allows |
|---|---|
| `pwm` | `pwm` |
| `pulses` | `pulses` |
| `sample` | `sample`, `value` |
| `uart` | `uart` |
| `checkpoint` | `checkpoint`, `restore` |
| `power` | `power` |
| `dac` | `analog`, pin mode `dac` |
| `touch` | pin mode `touch` |

`hello`, `pinmap`, `advance`, `stopped`, `edge`, `bye` need no capability. The
engine maps a pin as `dac` or `touch` only when the capability of the same name
is agreed. An endpoint lists these modes in its `hello` only when the engine
`hello` offers that capability: an engine from before LoHuWiKa#243 rejects an
unknown mode with `P0010`. An engine may offer `dac`, `touch` and `power` only
when its configuration uses them.
Unknown capability names are ignored (not an error), so that a newer side can
list more.

This draft is protocol version `0`. A side that implements this draft sends
`min` = `max` = `0`.

## 6. Pin map

After the handshake the engine sends exactly one `pinmap`. It names the target
and maps each used target pin to a circuit node and a mode.

| Mode | Endpoint may send on this pin | Engine may send on this pin |
|---|---|---|
| `out` | `edge`, `pwm`, `pulses`, `uart` | - |
| `in` | - | `edge`, `uart` |
| `adc` | `sample` | `value` |
| `dac` | `analog` | - |
| `touch` | - | `edge` |

- A pin name not in the target's `pins` list: `P0002`.
- A mode the pin does not offer (`modes` in `hello`): `P0010`.
- A pin used in a later message but not in `pinmap`: `P0002`.
- A message on a mapped pin with the wrong mode (for example `edge` from the
  engine on an `out` pin): `P0010`.
- `touch`: `edge` 1 = touched, 0 = released. Before the first `edge` the pin is
  untouched. The endpoint chooses the raw counts of its touch peripheral.
- Thresholds of `in` and `touch` pins (`v_il`, `v_ih`) are used by the engine to turn node
  voltages into levels. The endpoint receives them for logging and for hardware
  adapters with adjustable comparators.

## 7. Time model

- Unit: 1 ps. Integer only. The endpoint states its native resolution in
  `resolution_ps` per target. Its event times are multiples of it.
- `t_acc` starts at `0` after `pinmap`.
- **advance.** The engine grants the horizon `[t_acc, until]` with
  `advance {until}`. `until` must be greater than `t_acc` (otherwise `P0010`).
- **Run.** The endpoint runs the firmware from `t_acc` towards `until`.
- **Early stop.** At the first output event time `t_e` (`t_acc <= t_e <=
  until`) the endpoint sends every output event at `t_e`, then
  `stopped {at: t_e, reason: "event"}`, and stops. No event after `t_e`.
- **Horizon reached.** Without an output event the endpoint sends
  `stopped {at: until, reason: "horizon"}`.
- After `stopped`: `t_acc := at`.
- **Event time limits.** Every output event and every `sample` has
  `t_acc <= t <= until`. `t < t_acc`: `P0003`. `t > until`: `P0007`.
  Events in one `advance` have non-decreasing times.
- **Never back.** `t_acc` never decreases, except by `restore`. The endpoint
  never runs backwards.
- **Inputs.** In state `idle` the engine may send inputs (`edge`, `uart` on
  `in` pins, `edge` on `touch` pins) with `t >= t_acc` (otherwise `P0003`). They are pending. They
  must not lie after the `until` of the next `advance` (otherwise `P0007`,
  checked when the `advance` arrives). The endpoint applies an input at its
  time `t`, before the firmware executes at `t`.
- **Speculative inputs.** After an early stop at `t_e`, the endpoint discards
  every pending input with `t > t_e`. The engine sends them again if still
  valid. Inputs with `t <= t_e` stay applied.
- **`uart` inputs per byte.** For a `uart` input the rule above holds for each
  byte, not for the message. Byte `k` (counted from `0`) starts at
  `t + k * frame_ps` with `frame_ps = floor(frame_bits * 10^12 / baud)` and
  `frame_bits` = 1 start bit + 8 data bits + 1 parity bit (`8E1`, `8O1`) +
  1 or 2 stop bits (`8N1`: 10, `8E1`/`8O1`: 11, `8N2`: 11). After an early
  stop at `t_e` the endpoint discards every byte whose start bit lies after
  `t_e`; the earlier bytes stay applied, also a byte whose frame is still
  running at `t_e`. A message whose last byte starts at or before `t_e` loses
  nothing. If bytes were discarded and are still valid, the engine sends them
  again as a new `uart` message with `t` = start of the first discarded byte
  and the same `pin`, `baud` and `format`. Example: [11.5](#115-uart-input-cut-by-an-early-stop).
- **Causality assumption.** An output event at `t` changes engine inputs only
  at times after `t`. Firmware activity after an output event has a later time
  stamp (at least one `resolution_ps` step).
- **Samples.** `sample {t}` does not stop the endpoint. The endpoint waits for
  `value` and then continues. The engine has computed the horizon, so it can
  answer at once. At most one `sample` is open at a time.
- **Engine rollback.** The engine computes speculatively up to `until` and
  keeps its own snapshots. After an early stop at `t_e` it restores its
  snapshot at or before `t_e` and recomputes with the new events. This is not
  visible on the wire.
- **Endpoint checkpoints** (capability `checkpoint`). In state `idle` the
  engine may save the endpoint state with `checkpoint {id}` and later return
  with `restore {id}`. After `restore`: `t_acc := at` of that checkpoint, every
  pending input is discarded. This is the only way back in time.

## 8. States

Both sides track the same state. A message not allowed in the current state:
`P0008`.

| State | Entered | Allowed from engine | Allowed from endpoint |
|---|---|---|---|
| `connected` | connection open | `hello` | - |
| `hello_sent` | engine sent `hello` | - | `hello`, `bye` |
| `ready` | endpoint `hello` received | `pinmap`, `bye` | `bye` |
| `idle` | `pinmap` sent; `stopped` received; `checkpoint` or `restore` reply received | `advance`, `edge`, `uart`, `checkpoint`, `restore`, `bye` | `bye` |
| `running` | `advance` sent | `value` (only while a `sample` is open), `bye` | `edge`, `pwm`, `pulses`, `uart`, `power`, `analog`, `sample`, `stopped`, `bye` |
| `saving` | `checkpoint` sent | `bye` | `checkpoint`, `bye` |
| `restoring` | `restore` sent | `bye` | `restore`, `bye` |
| `closed` | `bye` sent or received, error, connection lost | - | - |

- `running` ends with `stopped` (to `idle`) or `bye` (to `closed`).
- `bye` with `reason` `"error"` is allowed from both sides in every state
  except `closed`, also before the handshake is finished. This includes `P0014`
  (`endpoint error: <endpoint code>: <message>`) from the endpoint, for example
  in state `hello_sent` when the emulator fails before its `hello`. See
  [9.13](#913-bye).
- Connection lost without `bye` (end of stream): `closed`. The engine reports
  it as `error P0006` only if a reply was due; otherwise as end of session.

## 9. Messages

15 messages. Directions: E = engine, P = endpoint.

### 9.1 `hello`

Direction: E to P, then P to E.

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"hello"` | message type |
| `role` | text | yes | - | `"engine"` or `"endpoint"` | sender role |
| `protocol` | map | yes | - | keys `min`, `max`: uint, `min <= max` | supported protocol versions |
| `software` | map | yes | - | keys `name`, `version`: text | sender program and its version |
| `capabilities` | list<text> | yes | - | at most 32 entries | see [section 5](#5-handshake) |
| `timeout_ms` | uint | engine only, required there | ms | 100 to 3 600 000 | `T_REPLY` for this connection |
| `selected` | uint | endpoint only, required there | - | inside both ranges | chosen protocol version |
| `targets` | list<map> | endpoint only, required there | - | 1 to 256 entries | available targets |

Target entry: `id` (text, `[a-z0-9_]`, 1 to 64 bytes), `name` (text),
`resolution_ps` (uint, at least 1), `pins` (list of 1 to 1024 maps:
`name` text, `modes` list<text> from `out`, `in`, `adc`, `dac`, `touch`; the last two only as
[section 5](#5-handshake) allows).

Example (engine):

```json
{
  "type": "hello",
  "role": "engine",
  "protocol": {"min": 0, "max": 0},
  "software": {"name": "lohuwika", "version": "0.4.0"},
  "capabilities": ["pwm", "pulses", "sample", "uart", "checkpoint"],
  "timeout_ms": 10000
}
```

Example (endpoint):

```json
{
  "type": "hello",
  "role": "endpoint",
  "protocol": {"min": 0, "max": 0},
  "selected": 0,
  "software": {"name": "lohuwika-emu", "version": "0.2.0"},
  "capabilities": ["pwm", "sample", "uart"],
  "targets": [
    {
      "id": "scripted",
      "name": "Scripted test microcontroller",
      "resolution_ps": 62500,
      "pins": [
        {"name": "PB5", "modes": ["out"]},
        {"name": "PD2", "modes": ["in"]},
        {"name": "PC0", "modes": ["adc", "in"]}
      ]
    }
  ]
}
```

### 9.2 `pinmap`

Direction: E to P. Once, in state `ready`. No reply on success. The endpoint
checks in this order and reports the first failure: target (`P0012`), pin
names (`P0002`), modes and thresholds (`P0010`).

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"pinmap"` | message type |
| `target` | text | yes | - | an `id` from the endpoint `hello` | chosen target |
| `pins` | list<map> | yes | - | 1 to 1024 entries, each pin once | mapped pins |

Pin entry: `pin` (text, required), `node` (text, required, circuit node name),
`mode` (text, required, `out`, `in`, `adc`, `dac` or `touch`), `v_il` and `v_ih`
(float, V, required for `in` and `touch`, not allowed otherwise, `v_il < v_ih`).

Example:

```json
{
  "type": "pinmap",
  "target": "scripted",
  "pins": [
    {"pin": "PB5", "node": "led_anode", "mode": "out"},
    {"pin": "PD2", "node": "button", "mode": "in", "v_il": 1.5, "v_ih": 3.0},
    {"pin": "PC0", "node": "sensor", "mode": "adc"}
  ]
}
```

### 9.3 `advance`

Direction: E to P. In state `idle`. Reply: output events, then `stopped`.

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"advance"` | message type |
| `until` | uint | yes | ps | greater than `t_acc` | end of the granted horizon |

Example:

```json
{"type": "advance", "until": 1000000000}
```

The engine never sends `advance` with `until` equal to `t_acc`; to wait without
time passing it sends nothing. Reason: the endpoint answers such an `advance`
with `P0010`, and every protocol error ends the session. Example:
[11.6](#116-advance-to-now).

### 9.4 `stopped`

Direction: P to E. Ends state `running`.

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"stopped"` | message type |
| `at` | uint | yes | ps | `"event"`: time of the events of this `advance`; `"horizon"`: equals `until` | new `t_acc` |
| `reason` | text | yes | - | `"event"` or `"horizon"` | why the endpoint stopped |

`"event"` needs at least one output event in this `advance`; `"horizon"`
allows none. Otherwise `P0010`.

Example:

```json
{"type": "stopped", "at": 250000000, "reason": "event"}
```

### 9.5 `edge`

Direction: P to E (pin mode `out`, state `running`), E to P (pin mode `in`
or `touch`, state `idle`).

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"edge"` | message type |
| `t` | uint | yes | ps | see [time model](#7-time-model) | time of the change |
| `pin` | text | yes | - | mapped pin | pin |
| `level` | uint | yes | - | `0` or `1` | new logic level; `touch`: `1` touched, `0` released |

An `edge` on an `out` pin also ends a running `pwm` or `pulses` on that pin.

Example:

```json
{"type": "edge", "t": 250000000, "pin": "PB5", "level": 1}
```

### 9.6 `pwm`

Direction: P to E. Capability `pwm`. Pin mode `out`.

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"pwm"` | message type |
| `t` | uint | yes | ps | see time model | start of the first period |
| `channel` | text | yes | - | 1 to 64 bytes | peripheral channel name, for display |
| `pin` | text | yes | - | mapped `out` pin | main output |
| `pin_n` | text | no | - | mapped `out` pin, not `pin` | complementary output |
| `period_ps` | uint | yes | ps | at least 1 | period (frequency = 10^12 / `period_ps` Hz) |
| `high_ps` | uint | yes | ps | 0 to `period_ps` | active time per period (duty = `high_ps` / `period_ps`) |
| `dead_ps` | uint | no, default 0 | ps | `2 * dead_ps <= period_ps` | dead time between `pin` and `pin_n` edges |
| `polarity` | text | yes | - | `"high"` or `"low"` | `"high"`: active = level 1 |

The waveform repeats until the next `pwm`, `pulses` or `edge` on the same pin.
`high_ps` 0 gives a constant inactive level, `high_ps` = `period_ps` a
constant active level. Integer times instead of frequency and duty in float:
exact and the same on every platform.

Example:

```json
{
  "type": "pwm",
  "t": 500000000,
  "channel": "timer1_a",
  "pin": "PB5",
  "period_ps": 40000000,
  "high_ps": 10000000,
  "polarity": "high"
}
```

### 9.7 `pulses`

Direction: P to E. Capability `pulses`. Pin mode `out`. For RMT and
WS2812-type data.

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"pulses"` | message type |
| `t` | uint | yes | ps | see time model | start of the first item |
| `channel` | text | yes | - | 1 to 64 bytes | peripheral channel name |
| `pin` | text | yes | - | mapped `out` pin | output |
| `items` | list<list<uint>> | yes | - | 1 to 65 536 pairs `[level, duration_ps]`, level `0` or `1`, duration at least 1 ps | levels in order |
| `idle` | uint | yes | - | `0` or `1` | level after the last item |

Example:

```json
{
  "type": "pulses",
  "t": 750000000,
  "channel": "rmt0",
  "pin": "PB5",
  "items": [[1, 400000], [0, 850000], [1, 800000], [0, 450000]],
  "idle": 0
}
```

### 9.8 `sample`

Direction: P to E. Capability `sample`. Pin mode `adc`. State `running`. The
endpoint waits for `value`.

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"sample"` | message type |
| `id` | uint | yes | - | 0 to 4 294 967 295 | request number, echoed in `value` |
| `t` | uint | yes | ps | see time model | sampling time |
| `pin` | text | yes | - | mapped `adc` pin | pin |

Example:

```json
{"type": "sample", "id": 7, "t": 600000000, "pin": "PC0"}
```

### 9.9 `value`

Direction: E to P. Answer to the open `sample`.

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"value"` | message type |
| `id` | uint | yes | - | `id` of the open `sample` | request number |
| `t` | uint | yes | ps | equals `t` of the `sample` | sampling time |
| `pin` | text | yes | - | equals `pin` of the `sample` | pin |
| `volts` | float | yes | V | finite | node voltage at `t` relative to ground |

`id`, `t` or `pin` different from the open `sample`, or no `sample` open:
`P0010`.

Example:

```json
{"type": "value", "id": 7, "t": 600000000, "pin": "PC0", "volts": 1.65}
```

### 9.10 `uart`

Direction: P to E (pin mode `out`, state `running`), E to P (pin mode `in`,
state `idle`). Capability `uart`.

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"uart"` | message type |
| `t` | uint | yes | ps | see time model | start bit of the first byte |
| `pin` | text | yes | - | mapped pin, mode as in direction | TX pin (P to E) or RX pin (E to P) |
| `baud` | uint | yes | bit/s | 1 to 100 000 000 | bit rate |
| `format` | text | yes | - | `"8N1"`, `"8E1"`, `"8O1"`, `"8N2"` | data bits, parity, stop bits |
| `data` | list<uint> | yes | - | 1 to 4096 bytes, each 0 to 255 | bytes, sent back to back from `t` |

Example:

```json
{
  "type": "uart",
  "t": 800000000,
  "pin": "PB5",
  "baud": 115200,
  "format": "8N1",
  "data": [72, 105, 10]
}
```

### 9.11 `checkpoint`

Direction: E to P (request, state `idle`), then P to E (reply). Capability
`checkpoint`.

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"checkpoint"` | message type |
| `id` | uint | yes | - | 0 to 4 294 967 295 | checkpoint number; an existing number is overwritten |
| `at` | uint | reply only, required there | ps | equals `t_acc` | time of the saved state |

Example (reply):

```json
{"type": "checkpoint", "id": 3, "at": 250000000}
```

### 9.12 `restore`

Direction: E to P (request, state `idle`), then P to E (reply). Capability
`checkpoint`. Error: `P0011`.

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"restore"` | message type |
| `id` | uint | yes | - | a saved checkpoint | checkpoint to return to |
| `at` | uint | reply only, required there | ps | `at` of that checkpoint | new `t_acc` |

Example (reply):

```json
{"type": "restore", "id": 3, "at": 250000000}
```

### 9.13 `bye`

Direction: both. Any state. Ends the connection.

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"bye"` | message type |
| `reason` | text | yes | - | `"done"` or `"error"` | normal end or error |
| `code` | text | `"error"` only, required there | - | a code from [section 10](#10-errors) | error code |
| `text` | text | `"error"` only, required there | - | exact text from section 10, at most 1024 bytes | error text |

After sending `bye` the sender sends nothing more and waits `T_BYE` for the
other side to close. The receiver closes at once. No reply to a valid `bye`.

Example:

```json
{
  "type": "bye",
  "reason": "error",
  "code": "P0002",
  "text": "unknown pin 'PB9' for target 'scripted'"
}
```

**Endpoint error `P0014`.** The endpoint reports its own error with `bye`
`reason` `"error"`, `code` `"P0014"` and `text`
`endpoint error: <endpoint code>: <message>`. Its own error = an error of the
emulator, adapter or hardware that ends the session and is no protocol error
(example: lohuwika-emu `EMU012`, ADC channel without mapped node). Rules:

- Allowed in every state except `closed`, also before the handshake is
  finished ([section 8](#8-states)).
- Only the endpoint sends `P0014`. The engine never sends it.
- `<endpoint code>`: the endpoint's own code, free text, at least 1 byte, no
  `:` and no whitespace (example `EMU012`). `<message>`: free text, at least
  1 byte. Whole `text` at most 1024 bytes, as for every `bye`.
- The engine shows it as `error P0014: <text>`. It does not report the end as
  lost connection or `P0006`.

A faulty `bye` is a protocol error like any other
([section 10](#10-errors)): the receiver sends `bye` with that code if it can
still write, then closes. Checks for `code` `"P0014"`, in this order:

| Fault | Code | Exact text |
|---|---|---|
| sent by the engine | `P0010` | `invalid value for 'code' in 'bye': P0014 is sent only by the endpoint` |
| `text` does not fit the template above | `P0010` | `invalid value for 'text' in 'bye': must match 'endpoint error: <endpoint code>: <message>'` |

In the second text `<endpoint code>` and `<message>` are literal, angle
brackets included. A missing field `text` stays `P0004`
(`malformed frame: missing field 'text' in 'bye'`), as for every required
field. Examples: [11.7](#117-endpoint-error).

### 9.14 `power`

Direction: P to E. Capability `power`. State `running`. No pin. Reports that
the firmware changed the power state of one part of the microcontroller, for
example sleep, a clock change or a radio transmit. It is an output event:
[time model](#7-time-model) rules as for `edge` (early stop, `P0003`,
`P0007`, non-decreasing times).

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"power"` | message type |
| `t` | uint | yes | ps | see [time model](#7-time-model) | time of the change |
| `domain` | text | yes | - | 1 to 32 bytes | part of the microcontroller, for example `cpu`, `radio`, `flash`, `adc` |
| `state` | text | yes | - | 1 to 32 bytes | new state of `domain`, for example `active`, `light_sleep`, `deep_sleep`, `tx`, `rx`, `idle` |
| `clock_hz` | uint | no | Hz | at least 1 | clock of `domain` from `t` on |
| `detail` | text | no | - | 0 to 64 bytes | extra data for the current lookup, for example `tx_power_dbm=20` |

- `domain` and `state` are free text, not a fixed list, so that a new target
  needs no protocol change. The endpoint documents the pairs of its targets.
- Engine use: the engine maps the pair `domain`/`state` (and `clock_hz`,
  `detail` where the part's data uses them) to supply currents from the
  library data of the microcontroller part. A pair the library data does not
  know gives one notice in the engine per pair and session; the current of
  that `domain` stays as before. An unknown pair is never a protocol error.
- A `domain` keeps its state until the next `power` for the same `domain`.
  Two `power` messages for the same `domain` at the same `t`: the later one
  wins. Messages for different domains are independent.
- Errors, checked in this order: state (`P0008`, for example `power` before
  `pinmap` or from the engine), capability (`P0009`), fields (`P0004` for a
  missing, unknown or wrongly typed field, `P0010` for a limit), time
  (`P0003`, `P0007`). `P0010` reasons: `must not be empty`, `must be at most
  32 bytes` (`detail`: 64), `must be greater than 0`. A negative `clock_hz`
  is not a `uint`: `P0004` (wrong type, [section 4](#4-data-model)).

Example:

```json
{
  "type": "power",
  "t": 1000,
  "domain": "cpu",
  "state": "light_sleep",
  "clock_hz": 80000000
}
```

Invalid examples (JSON lines, horizon `[0, 2000]`, `>` and `<` as in
[10.1](#101-invalid-examples)). The same cases are the conformance vectors in
[conformance/power.jsonl](conformance/power.jsonl).

`P0009`. Agreed capabilities without `power`:

```text
< {"type":"power","t":1000,"domain":"cpu","state":"light_sleep","clock_hz":80000000}
> {"type":"bye","reason":"error","code":"P0009","text":"message 'power' needs capability 'power', which was not agreed"}
```

`P0010`. Empty `domain`, `domain` of 33 bytes, `state` of 33 bytes,
`clock_hz` 0:

```text
< {"type":"power","t":1000,"domain":"","state":"active"}
> {"type":"bye","reason":"error","code":"P0010","text":"invalid value for 'domain' in 'power': must not be empty"}
< {"type":"power","t":1000,"domain":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","state":"active"}
> {"type":"bye","reason":"error","code":"P0010","text":"invalid value for 'domain' in 'power': must be at most 32 bytes"}
< {"type":"power","t":1000,"domain":"cpu","state":"sssssssssssssssssssssssssssssssss"}
> {"type":"bye","reason":"error","code":"P0010","text":"invalid value for 'state' in 'power': must be at most 32 bytes"}
< {"type":"power","t":1000,"domain":"cpu","state":"active","clock_hz":0}
> {"type":"bye","reason":"error","code":"P0010","text":"invalid value for 'clock_hz' in 'power': must be greater than 0"}
```

`P0003` and `P0007`. `t_acc` 500, horizon end 2000:

```text
< {"type":"power","t":400,"domain":"radio","state":"tx"}
> {"type":"bye","reason":"error","code":"P0003","text":"time 400 ps is before the start of the granted horizon 500 ps"}
< {"type":"power","t":2001,"domain":"radio","state":"tx"}
> {"type":"bye","reason":"error","code":"P0007","text":"time 2001 ps is after the end of the granted horizon 2000 ps"}
```

`P0008`. `power` before `pinmap`:

```text
< {"type":"power","t":0,"domain":"cpu","state":"active"}
> {"type":"bye","reason":"error","code":"P0008","text":"unexpected message 'power' in state 'ready'"}
```

### 9.15 `analog`

Direction: P to E. Capability `dac`. Pin mode `dac`. State `running`. The
firmware set, changed or switched off an analog output (DAC). It is an output
event: [time model](#7-time-model) rules as for `edge` (early stop, `P0003`,
`P0007`, one time per `advance`).

| Field | Type | Required | Unit | Limits | Meaning |
|---|---|---|---|---|---|
| `type` | text | yes | - | `"analog"` | message type |
| `t` | uint | yes | ps | see [time model](#7-time-model) | time of the change |
| `pin` | text | yes | - | mapped `dac` pin | pin |
| `on` | bool | yes | - | - | `false`: output off, high impedance |
| `volts` | float | `on` `true` only, required there | V | finite | output voltage without load, relative to ground |

- A `dac` pin starts off. It keeps its output until the next `analog` on the pin.
- `volts` is a voltage, not the code of the DAC: the endpoint knows resolution
  and supply. The output resistance is a setting of the engine.
- Several `analog` on one pin at the same `t`: the last one wins.
- Errors, checked in this order: state (`P0008`), capability (`P0009`), fields
  (`P0004`; `volts` with `on` `false` is an unknown field; `P0010` with reason
  `must be finite`), pin (`P0002`; other mode: `P0010` with reason
  `pin '<pin>' is mapped as '<mode>'`), time (`P0003`, `P0007`).

Example:

```json
{"type": "analog", "t": 10000000, "pin": "DAC1", "on": true, "volts": 1.65}
```

Valid and invalid cases:
[conformance/analog.jsonl](conformance/analog.jsonl). Cases of `touch` pins:
[conformance/touch.jsonl](conformance/touch.jsonl).

## 10. Errors

Protocol codes `P0001` to `P0014`. Own range, separate from the engine
diagnostics `E0001`... and the local emu codes `EMU...`. A side shows them as
`error <code>: <text>`.

**Every protocol error ends the connection.** The side that detects it:

1. does not apply the faulty message (no state change, `t_acc` unchanged),
2. sends `bye` with `reason` `"error"`, `code`, exact `text` (if it can still
   write),
3. waits at most `T_BYE`, then closes. State: `closed` on both sides.

No retry inside the connection. A new session needs a new connection and a new
handshake.

`P0014` is no protocol error. The endpoint uses it to report its own error,
which ends the session the same way (`bye`, `T_BYE`, `closed`). Rules:
[9.13](#913-bye).

Placeholders: `<t>`, `<h>`, `<u>`, `<n>` decimal integers; `<a>..<b>` version
ranges; `'<x>'` names in single quotes, as sent.

| Code | Exact text | Detected by | Rule |
|---|---|---|---|
| `P0001` | `no common protocol version: engine supports <a>..<b>, endpoint supports <c>..<d>` | endpoint (engine on a wrong endpoint `hello`) | [section 5](#5-handshake) step 4 |
| `P0002` | `unknown pin '<pin>' for target '<target>'` | endpoint (`pinmap`, inputs), engine (output events, `sample`) | [section 6](#6-pin-map) |
| `P0003` | `time <t> ps is before the start of the granted horizon <h> ps` | receiver of the message | `t < t_acc`, [section 7](#7-time-model) |
| `P0004` | `malformed frame: <detail>` | receiver | details below |
| `P0005` | `frame exceeds the maximum of 1048576 bytes` | receiver | [section 3](#3-framing) |
| `P0006` | `timeout: no <what> within <n> ms` | waiting side | [section 3.3](#33-timeouts) |
| `P0007` | `time <t> ps is after the end of the granted horizon <u> ps` | receiver | `t > until` |
| `P0008` | `unexpected message '<type>' in state '<state>'` | receiver | [section 8](#8-states) |
| `P0009` | `message '<type>' needs capability '<cap>', which was not agreed` | receiver | [section 5](#5-handshake) |
| `P0010` | `invalid value for '<field>' in '<type>': <reason>` | receiver | field limits in [section 9](#9-messages) |
| `P0011` | `unknown checkpoint <id>` | endpoint | `restore` |
| `P0012` | `unknown target '<target>'` | endpoint | `pinmap` |
| `P0013` | `only one client at a time` | endpoint | [section 2](#2-transport) |
| `P0014` | `endpoint error: <endpoint code>: <message>` | endpoint (own error, not a protocol error); the engine never sends it | [9.13](#913-bye) |

`P0004` details (exact):

| Detail | When |
|---|---|
| `length 0` | CBOR header with length 0 |
| `empty line` | JSON line without content |
| `not valid CBOR` | payload is no single well-formed CBOR item, or bytes follow it |
| `not valid JSON` | line is no valid UTF-8 JSON |
| `not a map` | top level is not a map/object |
| `CBOR tag not allowed` | a tag appears |
| `missing field 'type'` | no `type` |
| `unknown message type '<type>'` | `type` not in section 9 |
| `missing field '<field>' in '<type>'` | required field absent |
| `unknown field '<field>' in '<type>'` | field not allowed |
| `field '<field>' in '<type>' has wrong type` | type differs from the table |

`P0006` `<what>` (exact): `hello`, `complete frame`, `reply to '<type>'`
(`<type>` = the message that made the reply due), `close after bye`.

`<state>` in `P0008`: a state name from [section 8](#8-states).

`<endpoint code>` and `<message>` in `P0014`: set by the endpoint, limits in
[9.13](#913-bye).

### 10.1 Invalid examples

Each example violates exactly the rule of its code. `>` = engine to endpoint,
`<` = endpoint to engine. JSON lines, shortened only where marked.

`P0001`. Engine 0..0, endpoint 1..2:

```text
> {"type":"hello","role":"engine","protocol":{"min":0,"max":0},"software":{"name":"lohuwika","version":"0.4.0"},"capabilities":[],"timeout_ms":10000}
< {"type":"bye","reason":"error","code":"P0001","text":"no common protocol version: engine supports 0..0, endpoint supports 1..2"}
```

`P0002`. Target `scripted` has no pin `PB9`:

```text
> {"type":"pinmap","target":"scripted","pins":[{"pin":"PB9","node":"led","mode":"out"}]}
< {"type":"bye","reason":"error","code":"P0002","text":"unknown pin 'PB9' for target 'scripted'"}
```

`P0003`. `t_acc` = 250000000 after the last `stopped`:

```text
> {"type":"advance","until":500000000}
< {"type":"edge","t":200000000,"pin":"PB5","level":0}
> {"type":"bye","reason":"error","code":"P0003","text":"time 200000000 ps is before the start of the granted horizon 250000000 ps"}
```

The engine does not apply the `edge`. `t_acc` stays 250000000.

`P0004`. Required field `level` missing:

```text
< {"type":"edge","t":300000000,"pin":"PB5"}
> {"type":"bye","reason":"error","code":"P0004","text":"malformed frame: missing field 'level' in 'edge'"}
```

`P0005`. CBOR header `00 10 00 01` (length 1 048 577, one byte over the
maximum). The receiver reads no payload:

```text
> {"type":"bye","reason":"error","code":"P0005","text":"frame exceeds the maximum of 1048576 bytes"}
```

`P0006`. Engine `timeout_ms` 10000. The endpoint sends nothing for 10 000 ms
after `advance`:

```text
> {"type":"advance","until":500000000}
  (10000 ms without a message from the endpoint)
> {"type":"bye","reason":"error","code":"P0006","text":"timeout: no reply to 'advance' within 10000 ms"}
```

`P0007`. Horizon end 500000000:

```text
> {"type":"advance","until":500000000}
< {"type":"edge","t":500062500,"pin":"PB5","level":1}
> {"type":"bye","reason":"error","code":"P0007","text":"time 500062500 ps is after the end of the granted horizon 500000000 ps"}
```

`P0008`. `advance` before `pinmap`:

```text
> {"type":"advance","until":1000}
< {"type":"bye","reason":"error","code":"P0008","text":"unexpected message 'advance' in state 'ready'"}
```

`P0009`. Agreed capabilities without `checkpoint`:

```text
> {"type":"checkpoint","id":1}
< {"type":"bye","reason":"error","code":"P0009","text":"message 'checkpoint' needs capability 'checkpoint', which was not agreed"}
```

`P0010`. `level` 2:

```text
< {"type":"edge","t":300000000,"pin":"PB5","level":2}
> {"type":"bye","reason":"error","code":"P0010","text":"invalid value for 'level' in 'edge': must be 0 or 1"}
```

`P0011`. No checkpoint 9 saved:

```text
> {"type":"restore","id":9}
< {"type":"bye","reason":"error","code":"P0011","text":"unknown checkpoint 9"}
```

`P0012`. Endpoint offers only `scripted`:

```text
> {"type":"pinmap","target":"esp32s3","pins":[{"pin":"GPIO2","node":"led","mode":"out"}]}
< {"type":"bye","reason":"error","code":"P0012","text":"unknown target 'esp32s3'"}
```

`P0013`. A second client connects while the first is connected:

```text
< {"type":"bye","reason":"error","code":"P0013","text":"only one client at a time"}
```

`<reason>` texts of `P0010` are not yet fixed per field. Proposal: `must be 0 or
1`, `must be greater than <n>`, `must be at most <n>`, `must equal <x>`,
`mode '<mode>' not offered by pin '<pin>'`, `no sample open`. See
[open points](#12-open-points).

## 11. Worked examples

### 11.1 Overlapping versions (hypothetical numbers)

Engine `protocol` 1..3, endpoint 2..4. Common: 2..3. Highest: `3`. The
endpoint sends `"selected": 3`. Capabilities: engine `["pwm","uart"]`,
endpoint `["uart","checkpoint"]`, agreed `["uart"]`. Target list: in the
endpoint `hello`.

### 11.2 No common version

Engine 1..1, endpoint 2..3. Endpoint sends `bye` with
`P0001`, text `no common protocol version: engine supports 1..1, endpoint
supports 2..3`. Both sides `closed`.

### 11.3 advance, early stop, horizon

Target `resolution_ps` 62500 (16 MHz). Pin map as in [9.2](#92-pinmap).

| # | Message | `t_acc` after | Why |
|---|---|---|---|
| 1 | `> pinmap` | 0 | start |
| 2 | `> edge {t: 0, pin: "PD2", level: 1}` | 0 | input pending, `0 >= t_acc` |
| 3 | `> advance {until: 1000000000}` | 0 | horizon `[0, 1000000000]` |
| 4 | `< edge {t: 250000000, pin: "PB5", level: 1}` | 0 | first output event, `t_e` = 250000000 |
| 5 | `< stopped {at: 250000000, reason: "event"}` | 250000000 | early stop at `t_e` |
| 6 | engine restores its snapshot at or before 250000000, recomputes with the LED on | 250000000 | not on the wire |
| 7 | `> advance {until: 1250000000}` | 250000000 | horizon `[250000000, 1250000000]` |
| 8 | `< sample {id: 1, t: 600000000, pin: "PC0"}` | 250000000 | inside horizon, endpoint waits |
| 9 | `> value {id: 1, t: 600000000, pin: "PC0", volts: 1.65}` | 250000000 | engine has computed to 1250000000 |
| 10 | `< stopped {at: 1250000000, reason: "horizon"}` | 1250000000 | no output event |

Every time follows from [section 7](#7-time-model): 4 is in `[0, 1000000000]`;
5 equals the time of 4; 8 is in `[250000000, 1250000000]`; 10 equals `until`.

### 11.4 Event before the horizon

After step 5 above, `t_acc` = 250000000. Endpoint sends
`edge {t: 200000000}`. Engine: `P0003`, text `time 200000000 ps is before the
start of the granted horizon 250000000 ps`. The `edge` is not applied, `t_acc`
stays 250000000. Connection `closed`.

### 11.5 `uart` input cut by an early stop

Pin map as in [9.2](#92-pinmap) plus the RX pin
`{"pin": "PD0", "node": "rx", "mode": "in", "v_il": 1.5, "v_ih": 3.0}`.
`t_acc` = 800000000. 115200 bit/s, `8N1`: `frame_ps` =
floor(10 * 10^12 / 115200) = 86805555. Bytes of the message: `72` at
800000000, `105` at 886805555, `10` at 973611110.

| # | Message | `t_acc` after | Why |
|---|---|---|---|
| 1 | `> uart {t: 800000000, pin: "PD0", baud: 115200, format: "8N1", data: [72, 105, 10]}` | 800000000 | input pending, 3 bytes |
| 2 | `> advance {until: 1800000000}` | 800000000 | horizon `[800000000, 1800000000]` |
| 3 | `< edge {t: 850000000, pin: "PB5", level: 1}` | 800000000 | first output event, `t_e` = 850000000 |
| 4 | `< stopped {at: 850000000, reason: "event"}` | 850000000 | early stop; byte `72` (800000000) stays applied, `105` and `10` start after `t_e` and are discarded |
| 5 | `> uart {t: 886805555, pin: "PD0", baud: 115200, format: "8N1", data: [105, 10]}` | 850000000 | engine resends the 2 discarded bytes from the start of `105`; `886805555 >= t_acc` |
| 6 | `> advance {until: 1850000000}` | 850000000 | horizon `[850000000, 1850000000]` |

With `t_e` = 973611110 (start of `10`) nothing is discarded: every byte starts
at or before `t_e`.

### 11.6 `advance` to now

After step 5 of [11.3](#113-advance-early-stop-horizon), `t_acc` = 250000000.
An `advance` with `until` = `t_acc` breaks the limit of [9.3](#93-advance):

```text
> {"type":"advance","until":250000000}
< {"type":"bye","reason":"error","code":"P0010","text":"invalid value for 'until' in 'advance': must be greater than 250000000"}
```

Session `closed`. Hence the engine rule of [9.3](#93-advance): to wait without
time passing, the engine sends nothing.

### 11.7 Endpoint error

Pin map as in [9.2](#92-pinmap), but without `PC0`. The firmware reads ADC
channel 0 (pin `PC0`), which has no mapped node. The endpoint stops with its
own error `EMU012`:

```text
> {"type":"advance","until":1000000000}
< {"type":"bye","reason":"error","code":"P0014","text":"endpoint error: EMU012: ADC channel 0 has no mapped node"}
```

The engine shows
`error P0014: endpoint error: EMU012: ADC channel 0 has no mapped node`. Session `closed`. No `stopped`, `t_acc` unchanged.

The same `bye` is allowed before the handshake is finished, for example in
state `hello_sent` right after the engine `hello`.

Faulty: `text` without `<message>`. The engine rejects it with `P0010`:

```text
< {"type":"bye","reason":"error","code":"P0014","text":"endpoint error: EMU012"}
> {"type":"bye","reason":"error","code":"P0010","text":"invalid value for 'text' in 'bye': must match 'endpoint error: <endpoint code>: <message>'"}
```

## 12. Open points

For the final version (SIL-00). Not blocking this draft.

- Exact `<reason>` texts of `P0010` per field (proposal in
  [10.1](#101-invalid-examples)).
- High impedance and pull-ups: `edge` has only `0` and `1`. A pin that
  switches between `out` and `in` at run time is not covered.
- Several open `sample` requests (DMA ADC scans): one at a time for now.
- Unknown fields are an error (strict). Alternative: ignore, for minor
  extensions without a new version.
- Endpoint running ahead with its own rollback (lohuwika-emu stage E5) needs
  `checkpoint`/`restore` in both directions or a new message.
- Conformance suite and scripted fake endpoint: SIL-00, later tickets. First
  vectors: [conformance/power.jsonl](conformance/power.jsonl).

## 13. Draft changes

Protocol version stays `0` for every change below.

| Date | Ticket | Change |
|---|---|---|
| 2026-12-23 | LoHuWiKa#243 | New capability `dac` with pin mode `dac` and message `analog` ([9.15](#915-analog)), endpoint to engine, output event. New capability `touch` with pin mode `touch`: the engine sends `edge` ([section 6](#6-pin-map)). Additive: without the capabilities no message changes |
| 2026-12-14 | LoHuWiKa#043 | New code `P0014` `endpoint error: <endpoint code>: <message>`: the endpoint reports its own error (example lohuwika-emu `EMU012`) with `bye`, in every state ([9.13](#913-bye), [section 10](#10-errors)); examples [11.7](#117-endpoint-error). Engine rule in [9.3](#93-advance): never `advance` with `until` = `t_acc` (`P0010`, unchanged); example [11.6](#116-advance-to-now). Additive. A receiver that does not know `P0014` yet rejects it as unknown code (lohuwika-emu until emu#010) |
| 2026-12-11 | LoHuWiKa#123 | Early stop and `uart` inputs: the discard rule of [section 7](#7-time-model) holds per byte (start bit after `t_e`), the engine resends the discarded bytes as a new `uart` message; example [11.5](#115-uart-input-cut-by-an-early-stop). Clarification, no wire change; matches lohuwika-emu |
| 2026-12-11 | LoHuWiKa#097 | New capability `power` and message `power` ([9.14](#914-power)), endpoint to engine, output event. Additive: a side without `power` never sends it and agrees no `power` |
