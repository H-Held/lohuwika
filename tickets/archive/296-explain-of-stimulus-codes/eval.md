# 296 - Bug: `explain` does not know the codes E0260 to E0273 - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `explain` with each of these codes | exit 0, text with an example |
| C2 | R1 | negative | `explain E0299` | "unknown code", as before |
| C3 | R2 | negative | Code without a text in a test helper | found |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
