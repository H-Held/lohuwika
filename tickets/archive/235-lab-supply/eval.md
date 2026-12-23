# 235 - Lab supply with current limit - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Reference numbers by
`crates/lohuwika-cli/tests/data/sources/reference.py` into `reference.json`
(analytic formulas of the rd, OCV values read from the shipped CSV).

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika-libcheck check --deny-warnings library/
./target/release/lohuwika library-test library/
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | libcheck command | exit 0; 8 ids with `generic_` prefix; each CSV has SPDX and `# Source:` line |
| C3 | R2 | positive | Generated test: each parameter at `min` and `max` (1 s tran) | no engine error, outputs finite |
| C4 | R4,R5 | positive | Lab supply 12 V, 1 A limit, 100 Ohm load | `v_out` = 12 * 100/(100+0.005) within 0.1 %; `mode` = 1 |
| C5 | R5 | positive | Same supply, 5 Ohm load (CC region) | `i_out` = 1 A within 2 %; `mode` = 2; `v_out` = `i_out`*5 |
| C6 | R5 | negative | Crossover: loads 20, 14, 12, 10, 5 Ohm (v_set/i_limit = 12 Ohm), one `.tran` each | `i_out` never exceeds `i_limit` * 1.02 |
| C7 | R5 | positive | `.stim v_set steps 0:0 1m:10`, load 100 Ohm | slew time 0 -> 10 V = 1 ms within 5 %; edges start within 1 ns of 1 ms |
| C8 | R5 | negative | `enable` 0 | `|i_out|` < 1 nA with a 100 Ohm load, `mode` = 0 |
| C9 | R6 | negative | External 20 V source forced onto 12 V output, `sink_current` 0 | `i_out` >= -1 uA (no sinking) |
| C10 | R6 | positive | Same with `sink_current` 0.5 A | `i_out` between -0.5 A and -0.49 A |
| C11 | R4 | negative | `.stim v_set constant -3` | clamped to 0 V, `W0260 drive 'v_set' of 'X1' clamped to [0, 60] <n> times` |
| C47 | R2 | negative | Lab supply `r_out=0` | `error[E0202]: parameter 'r_out' = 0 outside [...]` |
| C50 | R7 | positive | Lab supply run of C4 and C5 | signals `mode`, `v_out`, `i_out`, `p_out` (= `v_out*i_out` within 0.1 %), `v_set_eff`, `i_limit_eff` exist and are finite |
| C51 | R7 | negative | Lab supply, any run in C4..C10 | `mode` takes only the values 0, 1, 2 |

## Required tests

- `src235_c04` ... `src235_c51` in `crates/lohuwika-cli/tests/sources.rs`
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances not loosened; wrong reference values lead to a decision.
