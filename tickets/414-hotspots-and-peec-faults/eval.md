# 414 - Faults in the hotspots of `field --freq` and in `peec` - Eval

## Setup

`cargo build --release --locked -p lohuwika-cli`. Boards from `tests/fixtures/make_emc.py`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `prima_two_port`, orders 45 and 46 | 45: error below 0.01 dB; 46: E1142, no file |
| C2 | R2 | positive | slot under an overlapping joint | same hotspots as with a common end point |
| C3 | R3 | positive | slot 4 mm with a pad on the track layer | `slot crossing` |
| C4 | R3 | negative | clearance of a through pad on the track | no `slot crossing` |
| C5 | R4 | negative | meander over a full plane | no `return path` |
| C6 | R4 | positive | two parallel tracks over a slot | `return path` at the slot |
| C7 | R5 | negative | GND track beside the signal over the GND plane | no entry for GND |
| C8 | R6 | negative | via at 2.2, return via at 1.2 mm | no `layer change` |
| C9 | R7 | negative | island without a port under a part of the track | one warning, no `return path` over it |
| C10 | R8 | positive | source name and its pad as ends of two ports | one pin |
| C11 | R9 | negative | `--fmax 1e-320` | usage error, exit 2 |

## Required tests

- all tests of `lohuwika-layout` and `lohuwika-cli`

## Done when

- All checks pass on Windows and Linux.
