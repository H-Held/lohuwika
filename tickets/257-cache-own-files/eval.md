# 257 - Cache deletes files that are not its own - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `firmware.bin` and `notes.tmp` in the cache folder, size limit reached, then `cache clear` | both files are still there |
| C2 | R1 | positive | own entries | removed as before |
| C3 | R2 | negative | limit smaller than one entry | no `cache: stored` |
| C4 | R3 | negative | `"plan_s":-1` with matching checksum | error with exit code, no panic |
| C5 | R4 | positive | cache folder inside of `--library`, two runs | second run is a hit |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
