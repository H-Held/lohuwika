# 394 - Version rules of libraries: `^0.x` and the order of prereleases - Eval

## Setup

`cargo test --release --locked -p lohuwika-libformat --lib`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `^0.2.0` with 0.2.5; `^1.2.0` with 1.9.0 | accepted |
| C2 | R1 | negative | `^0.2.0` with 0.3.0; `^1.2.0` with 2.0.0 | refused; the SPEC says so |
| C3 | R2 | positive | `alpha < alpha.1 < alpha.beta < beta < beta.2 < beta.11 < rc.1 < release` (list of SemVer section 11), `rc.2 < rc.10` | in this order |
| C4 | R2 | negative | comparison as text | C3 fails |

## Required tests

- `cargo test -p lohuwika-libformat -p lohuwika-libcheck`

## Done when

- All checks and required tests pass.
