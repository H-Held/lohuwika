# 041 - Summary

- Result: LoHuWiKa knows the timing tolerance of UART, I2C, SPI, USB, CAN and LIN with sources
  (`library/comm/tolerances.toml`). `lohuwika comm check` compares two rates; `[[comm_tolerance]]` of the
  project file changes a limit, only with a reason and never silently. The engine keeps violations of
  links (`Transient::check_link`). Docs: [comm-tolerance.md](../../../docs/api/comm-tolerance.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/041-comm-timing-tolerance/PROGRESS.md` on the ticket branch, the
  commit before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | CAN has a value only up to 125 kbit/s (3.16 % for both nodes), above it `missing` | the source gives no value that holds for every bit timing |
| 2026-12-22 | UART: rows for 5 to 10 bits, 16 and 8 samples per bit, limit = 2 x value per side | as the ticket decided for 8N1 |
| 2026-12-22 | `comm check` ends with exit code 3 for a violation, `run --strict` too | as a failed `.check` |
| 2026-12-22 | a test with a violation gets the status `error`, exit code 1 | R4: not 0 in test runs |
| 2026-12-22 | an override changes one mode, not the modes that share its limit | nothing changes unseen |
| 2026-12-22 | `comm_overrides` belongs to run report 1.4 and test report 1.1 | both versions are new since 177 and not released |
| 2026-12-22 | new code E0803 for a rate that is not above 0 | engine API needs an error |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test comm` (C1, C2, C5, C6, C9 to C14) | 14 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --lib comm_cmd` (C7, C8) | 2 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck --test comm` (C3, C4) | 2 passed; 0 failed |
| `cargo test --release -p lohuwika-core --test comm` | 2 passed; 0 failed |
| UART rows against the formula of the source (`uart_rows_follow_from_the_sampling`) | largest difference below 0.05 % points |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2327 passed 0 failed 16 ignored (batch of 018 033 041 072 078) |

## Test changes

TC-041-1: [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).

## Open points

- No unverified rows. All sources were read on 2026-12-22.
- No command reports links by itself yet. SIL-01 has to call `Transient::check_link`; until then
  `run --strict` has nothing to find.
- `lohuwika report --pdf` does not name overrides. It checks no links.
