# 402 - Versions of libraries: malformed prereleases are accepted - Eval

## Setup

`cargo test --release --locked -p lohuwika-libformat`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `1.0.0-rc.1`, `1.0.0-0`, `1.0.0-0a.x-y` | accepted |
| C2 | R1 | negative | `1.0.0-rc.01`, `1.0.0-rc..1`, `1.0.0-.`, `1.0.0-` | refused; in a manifest E0014 |

## Required tests

- `cargo test -p lohuwika-libformat -p lohuwika-libcheck`

## Done when

- All checks and required tests pass.
