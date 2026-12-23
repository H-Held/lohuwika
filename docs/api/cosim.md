# Co-simulation with firmware endpoints (`--cosim`)

Circuit and real firmware run together. LoHuWiKa is time master and drives
one or more endpoints (lohuwika-emu, later hardware adapters) by the protocol
in [DRAFT.md](../protocol/DRAFT.md). Ticket: LoHuWiKa#057 (task SIL-01,
engine side). Engine hooks (pin drivers, `advance_past`):
[transient.md](transient.md#pin-drivers-and-runs-without-piece-ends-rust-api).

```sh
lohuwika-emu serve --target scripted --listen tcp:127.0.0.1:4000 &
lohuwika run board.cir --cosim board.toml --events events.jsonl -o board.csv
```

Complete example with ESP32-S3 firmware:
[examples/esp32-demo](../../examples/esp32-demo/README.md).

- `--cosim <file.toml>`: endpoints and pin map. The netlist needs `.tran`.
- `--events <file>`: also write every pin event as a JSON line (only with
  `--cosim`; without the option no file is written).
- LoHuWiKa does not start the endpoint process; it connects to a running one.
- Without `--cosim` the run is the same as before, bit for bit.

## Config file

TOML, next to the netlist. One `[[endpoint]]` per endpoint, one
`[[endpoint.pin]]` per connected pin.

```toml
[[endpoint]]
name = "u1"                      # used in messages and in the events file
address = "tcp:127.0.0.1:4000"   # or "unix:/run/emu.sock"
timeout_ms = 10000               # T_REPLY, 100 to 3600000, default 10000
encoding = "cbor"                # "cbor" (default) or "json"
target = "scripted"              # optional, default: first target of the endpoint

[[endpoint.pin]]
pin = "LED"                      # pin name of the endpoint
net = "led"                      # net of the netlist
mode = "out"
v_high = 3.3
v_low = 0.0
r_out = 25.0                     # ohms, greater than 0
t_edge = 1e-9                    # optional, seconds, default 1e-9, 0 = ideal step

[[endpoint.pin]]
pin = "RX"
net = "rx"
mode = "in"
threshold_low = 1.0              # falling edge below this
threshold_high = 2.3             # rising edge above this
uart_baud = 115200               # optional: decode UART, send bytes
uart_format = "8N1"              # optional: 8N1 (default), 8E1, 8O1, 8N2

[[endpoint.pin]]
pin = "PC0"
net = "sense"
mode = "adc"                     # endpoint asks the voltage with `sample`

[[endpoint.pin]]
pin = "DAC1"
net = "vout"
mode = "dac"                     # endpoint sets the voltage with `analog`
r_out = 100.0                    # ohms, greater than 0
t_edge = 1e-9                    # optional, as for `out`

[[endpoint.pin]]
pin = "T1"
net = "finger"
mode = "touch"                   # a source in the netlist is the finger
threshold_low = 1.0              # released below this
threshold_high = 2.0             # touched above this
```

| Key | Table | Rule |
|---|---|---|
| `name` | endpoint | required, text, unique |
| `address` | endpoint | required; `tcp:<host>:<port>` with host `127.0.0.1`, `[::1]` or `localhost`; `unix:<path>` |
| `timeout_ms` | endpoint | integer 100 to 3600000 |
| `encoding`, `target` | endpoint | optional |
| `part` | endpoint | optional: library part whose supply current follows the `power` messages, [power.md](power.md) |
| `pin`, `net`, `mode` | pin | required; `mode` is `out`, `in`, `adc`, `dac` or `touch` |
| `v_high`, `v_low` | pin | required for `out`, not allowed otherwise |
| `r_out` | pin | required for `out` and `dac`, not allowed otherwise |
| `t_edge` | pin | optional for `out` and `dac` |
| `threshold_low`, `threshold_high` | pin | required for `in` and `touch`, low < high |
| `uart_baud`, `uart_format` | pin | optional for `in`; `uart_format` needs `uart_baud` |

Unknown keys and wrong types are errors (E1027 with file, line and column).
A net is found by its exact name, else by a unique case-insensitive match.

## Pins

- `out`: ideal source with `r_out` (built as resistor plus current source,
  no extra net in the CSV). Starts at `v_low`. `edge` sets `v_high` or
  `v_low` from its time on; the change is a ramp of `t_edge` (an ideal step
  into a diode can stop the Newton solver at any step size). `pwm`,
  `pulses` and `uart` become the same level schedule as the single edges:
  the CSV is the same. `pwm` with `dead_ps`: the turn-on edges of `pin` and
  `pin_n` are delayed by the dead time, the turn-off edges are not. At
  `high_ps` 0 and `high_ps` = `period_ps` both pins are constant, without
  dead time. A new `pwm` on the same two pins keeps it too: a pin that turns on
  waits until `dead_ps` (of the new message) after the other one turned off.
  `pin` and `pin_n` may be exchanged. Another `polarity` sets the new levels at
  once. Any other output on one of the pins in between ends this. `uart`: start
  bit, data bits LSB first, parity, stop bits, idle high after the frame; bit
  time `floor(1e12 / baud)` ps.
- `in`: the engine finds threshold crossings with hysteresis (rising above
  `threshold_high`, falling below `threshold_low`) and sends `edge` at the
  crossing time, interpolated linearly between two samples (error at most
  one step). Noise inside the band sends nothing. The first level is sent
  at time 0 only when it is high. With `uart_baud`: the engine decodes UART
  frames instead (sampled at the bit middles) and sends each good byte as
  `uart` at the start bit time; a frame with wrong stop bit or parity is
  dropped with a notice; no `edge` for this pin. An output event inside the
  frame can make the byte late, see [Timing rules](#timing-rules).
- `adc`: the endpoint sends `sample {t, pin}`; the engine answers `value`
  with the net voltage at `t` (linear between samples).
- `dac` (LoHuWiKa#243): source with a free voltage behind `r_out`. Starts off. `analog`
  `{t, pin, on, volts}` sets `volts` from `t` on, `on` `false` switches the output off: no
  current, only 1e-12 S to ground stay. A change takes
  `t_edge`: a linear ramp from one voltage to the next one; on and off change the
  conductance by equal factors in equal times. A change
  inside a ramp goes on from the value there. Of several `analog` at one time the last
  one counts. No extra net in the CSV.
- `touch` (LoHuWiKa#243): thresholds, hysteresis and times as for `in`. The engine sends
  `edge` 1 (touched) and 0 (released). Nothing is sent before the first touch.

`dac` and `touch` need the capability of the same name. The engine offers it only
when the config has such a pin.

The `pinmap` sends `v_il`/`v_ih` = `threshold_low`/`threshold_high` for
`in` and `touch` pins; `out`, `adc` and `dac` pins go without levels.

## Timing rules

Times on the wire are whole picoseconds; in the CSV and the events file
seconds (`ps / 1e12`). One window:

1. Snapshot at circuit time `T`. Run on to `T + max step` without a
   breakpoint (longer while a UART frame on an input pin is open). `until`
   = time reached, rounded up to ps. Protocol windows do not change the
   steps of the engine.
2. Input events from the new samples.
3. Per endpoint (in file order): `checkpoint`, inputs in `[t_acc, until]`,
   `advance {until}`. An early stop at `t_e` (output event) shrinks `until`
   for the next endpoints. `checkpoint` goes to every endpoint that offers
   it and has an `in`, `touch` or `adc` pin, and to all that offer it when the run
   has a second endpoint. One endpoint with only `out` and `dac` pins gets none.
4. Early stop: the engine goes back to its snapshot and lands on `t_e`. An
   endpoint with `checkpoint` that ran past `t_e`, or that got other inputs
   or `sample` answers than this engine run gives, goes back by `restore`
   and runs to `t_e` again. If it now stops earlier, step 4 runs again with
   that `t_e`. So with `checkpoint` on all endpoints, their order in the file
   does not change the result. Of several `value` answers for one time, the
   last one after `restore` counts.
5. The output events are set. The level changes just after `t_e`.

A UART byte is known only at the end of its frame. An output event inside
the frame (example: an endpoint sends the byte bit by bit with `edge`) ends
the window, and the byte goes out late: at `t_acc`, one window after the one in
which the frame ends. So an answer to the byte cannot change it. An endpoint gets one byte per frame, with the value of the final engine run.
Notice, once per pin:
`lohuwika: notice: cosim: <endpoint>.<pin>: input sent late at <t> s: an output event came inside its UART frame`.
Exception: an endpoint without `checkpoint` has the byte already when an
output event changes the frame, makes it bad or removes it. It keeps that byte, with the notice
`... UART byte sent before an output event changed its frame at <t> s (no checkpoint)`.

An endpoint without `checkpoint` cannot go back. Notices, once per pin:

- An input found before the time it has run to goes out late at `t_acc`:
  `lohuwika: notice: cosim: <endpoint>.<pin>: input sent late at <t> s: ...`.
- It got a `sample` answer for a time after the output event at `t_e`:
  `lohuwika: notice: cosim: <endpoint>.<pin>: sample answered before an output event at <t> s (no checkpoint)`.
- An input found when it is at the stop time already does not arrive (at the end of the
  run): `lohuwika: notice: cosim: <endpoint>.<pin>: input at <t> s lost: the endpoint is at the stop time (no checkpoint)`.

The run ends when every endpoint is at the stop time, rounded up to ps, and
the engine makes no more step (its last step can end up to 1e-14 s before the
stop time). An output event at that last ps is applied at the stop time.

`advance` never repeats `t_acc`. Every endpoint message restarts the reply
timer `timeout_ms`. At the end (or on any error) every endpoint gets `bye`
and the connection closes.

## Events file

One JSON object per line, keys sorted, times in seconds, in time order per
window. Both directions.

```json
{"endpoint":"u1","kind":"edge","pin":"LED","t":0.001,"value":1}
{"endpoint":"u1","kind":"uart","pin":"TX","t":0.0001,"value":[65]}
{"endpoint":"u1","kind":"pwm","pin":"LED","t":0.001,"value":{"channel":"t1","high_ps":250000000,"period_ps":1000000000,"polarity":"high"}}
{"endpoint":"u1","kind":"power","pin":"cpu","t":0.05,"value":{"state":"light_sleep"}}
{"endpoint":"u1","kind":"analog","pin":"DAC1","t":0.00001,"value":{"on":true,"volts":1.65}}
{"endpoint":"u1","kind":"pulses","pin":"LED","t":0.002,"value":{"channel":"t1","idle":0,"items":[[1,1000],[0,1000]]}}
```

`value`: `edge` 0 or 1; `uart` list of bytes; `pwm` the fields of the
message (`dead_ps` only when not 0); `pulses` the items `[level, ps]` and
the idle level; `analog` `on`, and `volts` when it is on.

## Errors

Messages go to standard error as `lohuwika: error <code>: <text>`, exit 1.
No CSV for E1020, E1021, E1024 to E1027 and E1029. For E1022, E1023 and
E1028 the CSV holds the samples up to the last time every endpoint
accepted, and its last line is `# stopped at <t> s`.

A failed write to the events file (example: disk full) does not stop the run:
every endpoint runs to the stop time and gets `bye`, nothing more is written
to the file. At the end E1027 comes once, exit 1, no CSV. When the run itself
also fails, its error comes first and decides about the CSV; E1027 is the
second line.

| Code | Text | When |
|---|---|---|
| E1020 | `endpoint <name>: cannot connect to <address>: <reason>` | no connection within 5 s |
| E1021 | `endpoint <name>: protocol <found> not supported, engine supports <list>` | no common protocol version; the endpoint gets `bye` P0001 |
| E1022 | `endpoint <name>: no reply within <ms> ms` | `timeout_ms` passed; the endpoint gets `bye` P0006 |
| E1023 | `endpoint <name> stopped: <code> <text>` | the endpoint sent `bye` with an error (`done` when it ended without one); also when it closed right after and the next message of the engine could not be sent |
| E1024 | `endpoint <name>: unknown pin '<pin>'` | pin not in the target of the endpoint |
| E1025 | `cosim pin <pin>: unknown net '<net>'` | net not in the netlist; nothing is connected |
| E1026 | `net '<net>' driven by two endpoint pins (<a>, <b>)` | two `out` or `dac` pins on one net |
| E1027 | `<file>:<line>:<col>: <problem>`, `<file>: cannot read: <reason>`, `<file>: --cosim needs a .tran analysis`, `cannot write events file <file>: <reason>`, `cosim pin <pin>: <driver problem>` | config file or events file |
| E1028 | `endpoint <name>: error <Pcode>: <text>`, `endpoint <name>: connection lost: <reason>` | the endpoint broke the protocol (the endpoint gets `bye` with that code) or the connection broke |
| E1029 | `endpoint <name>: unknown target '<id>', endpoint offers <list>`, `endpoint <name>: pin '<pin>' does not offer mode '<mode>'`, `endpoint <name>: pin '<pin>' needs capability '<cap>', which the endpoint does not offer` | target, mode or capability missing |

A failing simulation step stays `<netlist>: error: simulation failed:
<engine message>` (E1013 in the run report), with the partial CSV as for
E1022.

## Limits

- Hosts: loopback only (DRAFT section 3).
- lohuwika-emu does not offer `checkpoint` yet: inputs found late go out at
  `t_acc`, and `sample` answers after an output event of another endpoint stay
  as they are, both with a notice.
- lohuwika-emu does not offer `dac` and `touch` yet: such a pin ends with E1029.
- One net takes one `out` or `dac` pin. A pin that is a DAC and a digital output in turn
  is not covered.
- Write a negative `volts` of `analog` with a fraction (`-1.0`, not `-1`): a negative
  integer has the wrong type (`P0004`).
- `power` messages are checked and otherwise ignored (no supply current
  model yet).
