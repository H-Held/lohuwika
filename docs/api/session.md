# Live session: `lohuwika session`

`lohuwika session` runs one circuit on request. A program can change values on the way, for example turn a
potentiometer, and see the effect at once (LoHuWiKa#074). It talks JSON-RPC 2.0 on standard input and output.

- One JSON object per line, UTF-8. No batches.
- Requests are answered in their order. A request without `id` runs too, but gets no answer.
- Every answer has `lohuwika_api`. Requests may carry `expect_api` and `client`: [VERSION.md](VERSION.md#json-rpc).
- Clients ignore keys they do not know.
- For a file of requests (`lohuwika session < file`): a `stop` ends the `advance` before it as soon as it is read. Leave it out there.
- When the input is closed, the process ends within 1 s with exit code 0. Requests before the end get up to 0.7 s of it; an
  `advance` that needs longer stops where it is.

## Example

`>` goes to LoHuWiKa, `<` comes back. `rc.cir` is a low-pass of 1 kOhm and 1 uF at 1 V:

```spice
RC low-pass
V1 in 0 1
R1 in out 1k
C1 out 0 1u
.tran 10u 5m uic
.end
```

```text
> {"jsonrpc":"2.0","id":1,"method":"hello"}
< {"jsonrpc":"2.0","id":1,"lohuwika_api":"0.1","result":{"name":"lohuwika","version":"0.1.0","api":"0.1","protocol":0,"library_format":"0.2"}}
> {"jsonrpc":"2.0","id":2,"method":"load","params":{"netlist":"rc.cir"}}
< {"jsonrpc":"2.0","id":2,"lohuwika_api":"0.1","result":{"time":0.0,"signals":["v(in)","v(out)","i(v1)"],"warnings":[]}}
> {"jsonrpc":"2.0","id":3,"method":"advance","params":{"until":"1m"}}
< {"jsonrpc":"2.0","id":3,"lohuwika_api":"0.1","result":{"time":0.001,"done":true,"notices":[]}}
> {"jsonrpc":"2.0","id":4,"method":"snapshot"}
< {"jsonrpc":"2.0","id":4,"lohuwika_api":"0.1","result":{"id":1,"time":0.001}}
> {"jsonrpc":"2.0","id":5,"method":"set_param","params":{"element":"R1","key":"r","value":"2k"}}
< {"jsonrpc":"2.0","id":5,"lohuwika_api":"0.1","result":{"time":0.001}}
> {"jsonrpc":"2.0","id":6,"method":"advance","params":{"until":0.003}}
< {"jsonrpc":"2.0","id":6,"lohuwika_api":"0.1","result":{"time":0.003,"done":true,"notices":[]}}
> {"jsonrpc":"2.0","id":7,"method":"get","params":{"signals":["v(out)"],"from":0.003}}
< {"jsonrpc":"2.0","id":7,"lohuwika_api":"0.1","result":{"time":[0.003],"signals":{"v(out)":[0.8647]}}}
> {"jsonrpc":"2.0","id":8,"method":"set_param","params":{"element":"R1","key":"r","value":0}}
< {"jsonrpc":"2.0","id":8,"lohuwika_api":"0.1","error":{"code":-32003,"message":"E1112: R1.r must be > 0"}}
> {"jsonrpc":"2.0","id":9,"method":"restore","params":{"id":1}}
< {"jsonrpc":"2.0","id":9,"lohuwika_api":"0.1","result":{"time":0.001}}
> {"jsonrpc":"2.0","id":10,"method":"stop"}
< {"jsonrpc":"2.0","id":10,"lohuwika_api":"0.1","result":{}}
```

## Methods

A number in `params` is a JSON number, or a text as in a netlist: `"4.7k"`, `"10u"`. Times are in s.

| Method | `params` | `result` |
|---|---|---|
| `hello`, `lohuwika.version` | none | the object of [`lohuwika --version --json`](VERSION.md#command-line) |
| `load` | `netlist`: file. `library`: list of folders, as `--library`; may be left out | `time` 0, `signals`: all result columns, `warnings` |
| `advance` | `until`: run to this time | `time` reached, `done`: `false` after a `stop` or the end of the input, `notices`: new notices of the run |
| `set_param` | `element`, `key`, `value` | `time` from which the value counts |
| `get` | `signals`: list, without it all. `from`, `to`: first and last time, without them everything | `time`: list, `signals`: one list per signal |
| `snapshot` | none | `id`, `time` |
| `restore` | `id` | `time` of the snapshot |
| `stop` | none | `{}`; the process ends with exit code 0. A running `advance` ends early and is answered first |

### `load`

- Takes the netlist and starts at time 0, with the operating point unless the netlist says `uic`. It replaces the netlist before it, also
  when it fails.
- The netlist needs a `.tran` line. Its step and options count, its end time does not: `advance` goes further. A `pulse` without a width or a
  period has no end. Two things still use the end time: a sine without a frequency, and random values (`telegraph`, noise and random inputs of
  library parts). These stay constant after it; `warnings` names them.
- `warnings` also has the notices of the import.
- `.meas`, `.fft`, `.step` and co-simulation do not run.

### `set_param`

| `key` | Element | Value |
|---|---|---|
| `r`, `c`, `l` | resistor, capacitor, inductor | above 0 |
| `dc` | voltage or current source with a constant value | any |

- The value counts from the time the run has reached. The next step starts there; capacitors keep their voltage, inductors their current.
- An element in a subcircuit has its full name, as in messages: `x1.r1`.
- Not possible (E1111): coupled inductors, inductors with a table, sources with a waveform, values inside library parts.

### `snapshot` and `restore`

- `restore` goes back to the state, the samples and all values of `set_param` at the time of the snapshot. The same requests then give the
  same samples. When `set_param` came after the snapshot, the first step is short, as after every `set_param`: the samples then differ
  within the tolerance of the steps.
- Snapshots taken after the restored one are gone: their course did not happen.

### `progress`

A long `advance` sends a message without `id` at most every 100 ms; `id` in `params` is the one of the `advance`:

```json
{"jsonrpc": "2.0", "method": "progress", "params": {"id": 3, "time": 0.41, "until": 1.0}}
```

## Memory

All samples stay in RAM until the next `load`, and so do the snapshots. A client that runs for hours should load again from time to time.

## Errors

| Code | Message | When |
|---|---|---|
| -32001 | `E1110: no netlist loaded` | method that needs a netlist |
| -32002 | `E1111: unknown parameter <element>.<key>` | `set_param` |
| -32003 | `E1112: <element>.<key> must be > 0`, `E1112: the value is out of range` (too large or too small for a number) | `set_param`; nothing changed |
| -32004 | `E1113: unknown snapshot <id>` | `restore` |
| -32005 | `E1114: unknown signal <name>` | `get` |
| -32006 | `E1115: cannot load '<file>': <reason>` | `load`; the reason is the first error of the import |
| -32007 | text of the engine, for example `E0350: advance_to: time 0.001 is before current time 0.002` | `advance`, start of the run. After a failed step the run stays at the last accepted one ([codes](transient.md)) |
| -32010 | incompatible versions | [VERSION.md](VERSION.md#json-rpc) |
| -32700 | `Parse error: <reason>` | the line is no JSON |
| -32600 | `Invalid Request: <reason>` | no object, `jsonrpc` is not `"2.0"`, wrong `id`, no `method` |
| -32601 | `Method not found: <method>` | |
| -32602 | what is wrong with `params` | missing, unknown or wrong key |
