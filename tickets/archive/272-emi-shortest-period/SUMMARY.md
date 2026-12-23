# 272 - Summary

- Result: message E1353 and the docs name 33.4 ns (`3.34e-8 s`) as the shortest period of `lohuwika emi --period`; this
  value is accepted. Docs: [emi.md](../../../docs/api/emi.md).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/272-emi-shortest-period/PROGRESS.md` on the ticket branch, the commit before the
  archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | message and docs name 33.4 ns | 1 / 30 MHz = 33.33 ns, rounded up to three digits |
| 2026-12-23 | the limit stays 1 / 30 MHz | with 33.3 ns the first harmonic lies above 30 MHz: nothing to measure |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test emi` (C1, C2) | 13 passed; 0 failed |
| the same without the fix | `shortest_named_period_is_accepted` fails, as wanted |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2611 passed 0 failed 17 ignored (batch of 271 276 272 268 274) |

## Test changes

TC-272-1, `emi::tests::runs_and_periods_that_do_not_fit`: E1353 names `3.34e-8 s`. Evidence: 1 / 30 MHz = 3.3333e-8 s,
so the old text named a refused value. With the old message the test fails. Recorded in docs/TEST_CHANGES.md.

## Not verified, open points

- A period from 33.33 ns to 33.4 ns is accepted although the message names 33.4 ns.
