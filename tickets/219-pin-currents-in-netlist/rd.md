# 219 - Pin currents of subcircuit and part instances in the netlist

- Status: in-progress
- Difficulty: hard (current of internal branches summed per pin, naming, output columns)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/219-pin-currents
- Merge into: dev
- Needs: none
- Related: 220 (`.meas` expressions), 177 (limits use `I(pin)` inside parts)
- Decision: none
- Version impact: Y

## Goal

The current into a pin of an `X` instance cannot be measured from the netlist.
Users insert 0 V sources by hand. Allow `i(xN.pin)` as output signal, in
`.meas` and in `.check`. Source: gap list of the Lichtmodul v1.3 part library (Henry, 2026-12-21), item L7.

## Requirements

- R1: Signal `i(<instance>.<pin>)` for `X` instances and library parts: current
  into the pin, positive into the part.
- R2: Usable in `.probe`/output columns, `.meas`, `.check`.
- R3: Same value as a 0 V source in series with the pin, ≤ 1e-9 relative (plus
  1e-12 A absolute), every time point, and the waveforms of all other signals unchanged by the probe.
- R4: KCL per instance: |sum of all pin currents| ≤ 1e-12 A + 1e-9 · largest
  |pin current|. Not for instances that use node `0` or another global node
  inside: their current does not all pass the pins.
- R5: `crates/README.md` and `docs/api/` updated (remove "`i(...)` inside expressions" from not supported where it now works).

## Edge cases and errors

- Unknown instance: `E0520` `unknown instance in i(): <name>`, exit 1.
- Unknown pin: `E0521` `instance <name> has no pin <pin>`, exit 1.
- Nested subcircuits `i(x1.x2.pin)`: supported, same rule.

## Affected areas

- `crates/lohuwika-spice/`, `crates/lohuwika-core/` (probe), `crates/lohuwika-cli/`, docs

## Out of scope

- Arithmetic in `.meas` (220).

## Decisions and assumptions

- 2026-12-21: exit 1, not 2: `lohuwika --help` defines 1 = netlist or simulation error, 2 = invalid command line.
- 2026-12-21: sign "into the part" like SPICE device currents (assumed).
- 2026-12-21: codes E0520, E0521 free on 2026-12-21 (assumed).
- 2026-12-21: a subcircuit may use node `0` inside, then the pin sum is not zero; bounds got an absolute floor for zero crossings.
