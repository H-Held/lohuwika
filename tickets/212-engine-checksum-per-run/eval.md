# 212 - Program checksum: 40 MB hashed on every run that builds a key - Eval

## Setup

Release build. Base and branch interleaved, median of 5.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3 | positive | `--timing` or profile of a cache miss, second run | program part below 10 ms, or reason recorded |
| C2 | R2 | negative | entry stored by one build, lookup with another build (same version) | miss, never a hit |
| C3 | R4 | positive | same binary, two runs | second run hits |

## Required tests

- `crates/lohuwika-cli/tests/cache.rs`; all fast tests

## Done when

- All checks and required tests pass.
