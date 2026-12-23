# 282 - Protocol: a negative integer is refused where a float is expected

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/282-protocol-negative-integer
- Merge into: dev
- Needs: none
- Related: 243, 043
- Decision: none
- Version impact: Z

## Goal

DRAFT section 4 says that a float field accepts integer forms. A negative integer (`"volts": -1`) gives `P0004`;
`1` and `-1.0` are accepted. Several JSON writers print `-1.0` as `-1`, so an endpoint can fail with a right value.
Tests of the codec (`value.rs`) fix the refusal today.

## Requirements

- R1: Float fields accept negative integers in JSON and CBOR.
- R2: Integer fields still refuse them with the same text.
- R3: The changed tests of the codec are recorded as test changes; evidence is DRAFT section 4. Conformance vector for both encodings.

## Edge cases and errors

- Integers below -2^53: the nearest float.

## Affected areas

- `crates/lohuwika-cosim/src/value.rs`, `protocol.rs`, `docs/protocol/conformance/`, `docs/api/cosim.md` (sentence about `-1.0`).

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by 243.
