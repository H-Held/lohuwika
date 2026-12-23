# 173 - Shooting with detected period (`--shoot auto`) - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). Circuits `buck.cir`, `dc.cir` from `crates/lohuwika-cli/tests/data/shooting/` (LoHuWiKa#030).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1,R2 | positive | `lohuwika run --shoot auto --steady "v(sw)" buck.cir` | exit 0; residual <= 1 |
| C2 | R1 | negative | `lohuwika run --shoot auto buck.cir` | stderr `error[E0361]: --shoot auto needs --steady <probe>`, exit 1, no CSV |
| C3 | R3 | positive | Compare C1 with `lohuwika run --shoot 1e-5 buck.cir` | `x0` equal within `shoot-tol`; CSV header has `# shooting: period=... s (auto, probe v(sw))`, period within 1e-3 relative of 1e-5 |
| C4 | R2 | negative | `--shoot auto --steady "v(out)" dc.cir` (no edges, no period) | stderr `error[E0364]: shooting: no period detected on 'v(out)' before t=... s`, exit 1, no CSV |
| C5 | R4 | positive | C1 stderr | one line `shooting: period ... s detected on 'v(sw)' at t=... s`, before any shooting output |
| C6 | R4 | negative | `--shoot 1e-5 buck.cir` (no `auto`) | no line `shooting: period ... detected`; CSV identical to #030 C1 output |
| C7 | R1 | negative | `--shoot auto --steady "v(nothing)" buck.cir` | stderr `error[E0320]: steady: probe 'v(nothing)' not found`, exit 1, no CSV |
| C8 | R3 | negative | Compare C1 with `--shoot 1.1e-5 buck.cir` (period 10 % wrong) | `x0` differs by more than `shoot-tol` or that run ends with `E0360`; comparison reports the mismatch |

## Required tests

- `shoot173_c01` ... `shoot173_c08` in `crates/lohuwika-cli/tests/shooting_auto.rs`; all tests of #030 and #018.

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands pass. E0361 and E0364 explained and tested. No change to the results of #030 and #018.
