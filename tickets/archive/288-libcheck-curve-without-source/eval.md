# 288 - `lohuwika-libcheck`: report a curve file without `# Source:` line - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | Temporary library, curve file without the line; with an empty one | warning with exact code and text, once |
| C2 | R1 | positive | The same file with the line | no warning |
| C3 | R2 | positive | `lohuwika-libcheck validate library` | exit 0, no such warning |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
