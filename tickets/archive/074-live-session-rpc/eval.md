# 074 - Live session - Eval

## Setup

`cargo build --release --locked`. Test driver script in `crates/lohuwika-cli/tests/session.rs`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | start `lohuwika session`, send `hello` | reply has `api` equal to `lohuwika --version --json` |
| C2 | R2 | positive | `load` RC, `advance 5m`, `get v(out)` | values equal `lohuwika run` up to 5 ms within 1e-9 V |
| C3 | R3 | positive | at 5 ms `set_param R1 r 2k`, `advance 10m` | `v(out)` continuous at 5 ms (jump < 1 mV), τ after 5 ms = 2 ms ±1 % |
| C4 | R3 | negative | `set_param R1 r 0` | error `-32003`, `E1112: R1.r must be > 0`, next `get` unchanged |
| C5 | R2 | positive | `snapshot`, `advance`, `restore`, `advance` | second result equals first within 1e-12 |
| C6 | R4 | positive | `advance 1` on a long run | `progress` notifications, gaps ≥ 100 ms |
| C7 | - | negative | `advance` before `load` | `-32001`, `E1110: no netlist loaded` |
| C8 | - | negative | `set_param R9 r 1k` | `-32002`, `E1111` |
| C9 | - | negative | close stdin | process gone within 1 s, exit 0 |
| C10 | R5 | positive | example transcript in docs replayed by test | identical replies (times masked) |
| C11 | R1 | negative | message without `"jsonrpc":"2.0"` | error `-32600` |
| C12 | R2 | negative | `restore` with unknown id | `-32004`, `E1113: unknown snapshot <id>` |
| C13 | R4 | negative | `advance` that ends in < 100 ms | no `progress` notification |
| C14 | R5 | positive | link check `docs/api/session.md` | all links valid |
| C15 | R5 | negative | temp copy of `docs/api/session.md` with one broken link, link check | check fails and names the link |

## Required tests

- `all`

## Done when

- All checks pass.
