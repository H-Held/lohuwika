# 230 - Noise sources in the engine - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Test parts for edge cases live in
`crates/lohuwika-cli/tests/data/loads/` (test-only parts, `generic_*` ids).

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika library-test library/
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C10 | R5 | positive | Test burst part with `seed = 7` in `[model.noise]`, `.tran` 1 s, run twice | both CSV outputs byte-identical, at least one burst |
| C11 | R5 | negative | Copy of that test part with `seed = 8` | CSV differs from seed 7 in at least 1 sample |
| C12 | R5 | negative | Test burst part without `seed` in `[model.noise]` | `error[E0232]: noise source '...': seed required` |
| C22 | R5 | positive | Test parts of type `white` and `pink`, each with a fixed `seed`, run twice | each pair byte-identical, output not constant |
| C23 | R5 | negative | Same parts with another `seed` | each CSV differs in at least 1 sample |

## Required tests

- Tests `lib230_c10` ... `lib230_c23` in `crates/lohuwika-cli/tests/noise_sources.rs`
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`
- Golden test and CLI golden test unchanged and passing.

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Every new E-code has an `explain` text and a negative test.
