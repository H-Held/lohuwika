# 357 - Progress

Updated: 2026-12-30 13:14 UTC

## State

`.temp` with one number or one `{expression}` stays a line. Positive and negative tests are written.

## Next step

Batch run with 354, then merge into `dev`.

## Decisions and assumptions

- 2026-12-30: a number out of the range of `run`, for example `.temp -300`, stays too. `run` refuses it with E0510 and
  the line. A comment would hide the mistake.

## Ideas

None.

## Rejected approaches

None.

## Tests

| Command | Result (summary line) |
|---|---|
| `temperature_forms`, `t357_temperature` against the code before the fix | both FAILED: the line is a comment |
| `cargo test --release -p lohuwika-spice -p lohuwika-cli --lib --test import_asc` after the fix | 128, 29, 109 passed; 0 failed |

## Test changes

TC-357-1: `noise_and_pole_zero_forms` and `t326_c2_unsupported_lines_next_to_noise` name `.temp 0 50` instead of
`.temp 50` as a line that `run` does not take. Reason: `run` reads one temperature since 218. With the old expectation
both fail on the new code (seen).

## Open problems

None.
