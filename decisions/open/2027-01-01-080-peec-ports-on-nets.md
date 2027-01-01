# 080: nets as ports of the reduced board model

- Ticket: 080
- Asked: 2027-01-01, dennisclaude1
- Status: open

## Question

Requirement R1 of 080 says "ports = named pads/nets". Today a port of `lohuwika layout peec` is a pair of pads or of
`[[dc_source]]`/`[[dc_sink]]` areas, for example `J1.1:J2.1`. Should a net name also be possible, and what should it mean?

## Why it matters

The model knows resistance and inductance of the copper, but no capacitance, so there is no common ground. A net is a whole piece of
copper with different voltages along it: a port needs two places on it. Details:
[080](../../tickets/archive/080-prima-reduction/rd.md), [tool `peec`](../../docs/api/layout.md).

## Options

| Option | Consequences |
|---|---|
| A: stays as it is, pads and areas only | Nothing to do. The user names two pads for each port |
| B: a net name means every pad of the net | `--ports VCC` makes one port from each pad to the first pad of the net. Short to write; many ports on big nets, so a bigger model |
| C: nets against a common ground | Needs capacitance in the board model first: an own, large ticket |

## Recommendation

A, and B later if somebody needs it.

## Blocked

Nothing. 080 merges with A.

## Can continue

Everything.

## Answer
