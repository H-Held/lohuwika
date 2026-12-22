# 041 - Progress

Updated: 2026-12-22 21:20 UTC

## State

Done: table `library/comm/tolerances.toml`, reader in `lohuwika-libformat`, `Transient::check_link` in
the engine, `lohuwika comm check`, `[[comm_tolerance]]`, `run --strict`, reports, docs.

## Next step

Merge after 033. The branch contains 018 and 033.

## Decisions and assumptions

- 2026-12-22: all limits were read in the source documents; no row has `verified = false`.
- 2026-12-22: CAN: only 125 kbit/s and slower has a value (3.16 %, both nodes); above it depends on the bit timing: `missing`.
- 2026-12-22: `comm check` ends with exit code 3 for a violation, as a failed `.check`.
- 2026-12-22: `lohuwika test` gives a test with a violation the status `error` (E0800, exit 1).
- 2026-12-22: an override of one mode does not change the modes that share its limit.
- 2026-12-22: `comm_overrides` is a further field of run report 1.4 and test report 1.1; both versions are not released.
- 2026-12-22: new code E0803 for a rate that is not above 0 (engine API).
- 2026-12-22: the result of the operating point is boxed inside the engine: `SimResult` got larger (clippy).

## Tests

| Command | Result (summary line) |
|---|---|
| fast tests of core, libformat, libcheck, cli | 1559 passed, 2 failed; both fixed and passed after that |
| `cargo test --release -p lohuwika-cli --test comm` | 14 passed; 0 failed |

## Test changes

- TC-041-1: new field in two literals of the unit test `junit_text_of_checks_and_of_an_error`.

## Open problems

- No command reports links by itself yet; SIL-01 has to call `Transient::check_link`.
