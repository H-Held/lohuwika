# 156 - Co-simulation: endpoint that answers a late UART byte - Eval

## Setup

`cargo build --release --locked`. Scripted endpoint of
`crates/lohuwika-cli/tests/cosim.rs`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | answer at the time of the byte | one byte, 65; no notice with `(no checkpoint)` |
| C2 | R2 | positive | answer after 10 us, 10 ns, 1 ps | one byte, 65; number of `advance` messages differs by at most 10 |
| C3 | R3 | negative | `uart` 65, then `edge` 0 at +75 us, 1 at +100 us, no `checkpoint` | notice `UART byte sent before ...` once |
| C4 | R3 | negative | reader first, frame cancelled before its start bit | same notice once |
| C5 | R4 | negative | tests `t154_*` and `c17` | pass; a changed expected time of a late byte is recorded |

## Required tests

- One test per check, in addition to all fast tests.

## Done when

- All checks and required tests pass.
