# 282 - Summary

- Result: `float` fields of the co-simulation protocol accept negative integers (`"volts": -1`) in JSON and CBOR, as
  DRAFT section 4 says; `uint` fields still give `P0004`. New conformance vectors for both encodings. Docs:
  [conformance](../../../docs/protocol/conformance/README.md).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/282-protocol-negative-integer/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | a decoded negative integer becomes `Value::Float` with the nearest float | only `float` fields can take it, and `uint` fields refuse a float with the same text as before; no new variant of the public enum |
| 2026-12-23 | the vectors are in a new file `negative-integers.jsonl` with the CBOR bytes in hex | the encoder of the project writes `float64` only, so a CBOR integer needs given bytes; the count of 25 in `c9_c11_analog_and_touch_vectors` stays |
| 2026-12-23 | DRAFT.md is unchanged | section 4 already says it: `float` accepts an integer form in JSON, and CBOR decoders also accept integers |

## Rejected approaches

- A new variant for negative integers: every match needs it, and no field uses it.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cosim` | 36 passed; 2 failed: the two tests that must change (below), nothing else |
| `negative_integers` with the old `value.rs` | C1 and the rounding test fail, as wanted; C2 passes |
| `cargo test --release -p lohuwika-cli --test cosim --test cosim_pin_modes --test protocol_draft --test protocol_pin_modes --test test_pairs`, without medium and slow | 102 passed; 0 failed; 1 ignored |
| clippy, whole workspace; `cargo fmt --all --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2933 passed 0 failed 17 ignored (batch of 282 280 236 014 016) |

## Test changes

Both, in a commit of their own: they are unit tests in
`crates/lohuwika-cosim/src/value.rs`. Evidence: DRAFT section 4, table row `float`: "number; an integer form
like `3` is accepted" and "decoders also accept integers". RFC 8949, appendix A: `20` is -1.

- TC-282-1, `rfc_8949_examples_encode_and_decode`: `from_cbor(&hex("20"))` gives `Ok(Value::Float(-1.0))`
  instead of `Ok(Value::Other)`. The comment above it must no longer name -1. Byte string and null stay `Other`.
- TC-282-2, `json_types`: `v.get("c")` (`"c":-1`) gives `Some(&Value::Float(-1.0))` instead of
  `Some(&Value::Other)`.

Both still find a wrong decoder: `Other`, another number or a `Uint` fails them.


## Not verified, open points

- The two tests above fail until they are changed. Their later lines were not reached; the same facts (byte
  string, null) are checked in `tests/negative_integers.rs`.
- Not run with lohuwika-emu. Its decoder is in another repository and was not checked for the same fault.
- Medium and slow tests, Windows and macOS were not run by the ticket agent.
