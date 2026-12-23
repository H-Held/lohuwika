# 236 - Solar panel: irradiance, temperature, shading - Eval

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
| C31 | R14 | positive | Solar, STC (1000 W/m2, 25 degC), reference module `voc` 37 V, `isc` 9 A, `vmp` 30 V, `imp` 8.3 A, 60 cells; voltage source PWL 0 to 40 V in `.tran` | `v_mod` at `i_mod` = 0 is `voc` within 0.5 %; `i_mod` at 0 V = `isc` within 0.5 %; max `p_mod` = `vmp*imp` within 2 % at `v_mod` = `vmp` within 3 % |
| C32 | R14 | positive | `irradiance` 200 | short-circuit current = `isc`*0.2 within 1 %; `voc` equals reference.json (diode formula) within 1 % |
| C33 | R14 | positive | `cell_temp` 50 degC | `voc` equals reference.json within 1 %; `isc` = `isc*(1+tc_isc*25)` within 0.5 % |
| C34 | R14 | negative | `vmp` >= `voc` | error names the relation `vmp < voc`; exact text recorded in `PROGRESS.md` and asserted; no CSV |
| C35 | R14 | negative | `irradiance` 0 | `i_mod` <= 1 nA at 0 V (dark diode only), `p_mod` <= 0 within 1e-6 W for forward bias test; no power generated |
| C36 | R15 | positive | `+shading`, `shade_3` = 0 | max `p_mod` between 0.60 and 0.67 of unshaded max; `n_bypass` = 1 at the maximum power point |
| C37 | R15 | negative | `+shading`, `shade_k` = 1 for all | `n_bypass` = 0 along the whole sweep up to `vmp`; result equals unshaded within 1 % |
| C38 | R16 | positive | STC, at `vmp` | `efficiency` = `p_mod / (1000 * area) * 100` within 0.5 % |
| C55 | R16 | negative | Solar without `+shading`, full sweep | `n_bypass` = 0 for every point |

## Required tests

- `src236_c31` ... `src236_c55` in `crates/lohuwika-cli/tests/sources.rs`
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances not loosened; wrong reference values lead to a decision.
