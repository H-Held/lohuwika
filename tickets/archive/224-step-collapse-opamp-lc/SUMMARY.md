# 224 - Summary

- Result: both netlists reach 80 ms. LED current at 80 ms: 0.10253 mA and 1.00256 mA (reference
  0.1029 mA and 1.0029 mA, limit 1 %). Exit 3, only `m_vled` fails, as expected.
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/224-step-collapse-opamp-lc/PROGRESS.md` on the ticket branch,
  last commit before the archive commit

## Cause

- `abstol=1e-12` also held for node voltages. Rounding moves the nodes of this 24 V circuit by up
  to 2e-11 V. The step control took that for a local error and cut the step. A smaller step makes
  the noise larger: the current of the 50 nF capacitor is `C / h` times the last bit of 24 V. So
  the step fell to 1e-13 s and stayed there. ngspice uses `abstol` for currents only.
- The last Newton attempt (LoHuWiKa#170) estimates the rounding with random signs. In all 4
  patterns the nodes `ledp` and `kat`, joined by the 50 nF, had opposite signs. The common part,
  which drives the current of `VMESS`, was missing. Result: `Newton iteration failed`.
- The opamp model (`Cp`, `Bo`) is not involved.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | Local error of a node voltage: at least 1e-11 V. Newton and currents keep `abstol` | Size of the measured noise. Runs with `abstol` of 1e-11 or more keep their bits |
| 2026-12-22 | 16 sign patterns, not 4 | Only used in the last attempt, so no cost in normal runs |
| 2026-12-22 | Error of the first report (`maximum step count`) not reproduced | Current builds stop earlier, at t = 0 s, with `Newton iteration failed`. With 16 patterns alone the run crawls at 1e-13 s, as in the report |

## Rejected

- Floor 1e-9 V or 1e-10 V: another step pattern in `kcl_mos_switch` (211), residual 5e-15 A at a
  limit of 4e-15 A. That is rounding (245), but the limit is not mine to change.
- One of the two changes alone: with only the floor Newton fails (t = 8.3 ms and 2.8 ms), with only
  16 patterns the run does not end within 120 s.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --test regress_224` | `3 passed; 0 failed` |
| `spread_finds_the_common_error_of_two_joined_nodes` with 4 patterns | fails, as wanted |
| both netlists with the engine before the fix | `Newton iteration failed` (t=0 s, dt=2.73e-13 s) |
| time, release without LTO, median of 3, machine busy (load 9 to 12) | 33.4 s (0.1 mA), 9.9 s (1 mA); limit 60 s |
| `lohuwika-libcheck check` on the test library | `0 errors, 0 warnings` |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 1912 passed 0 failed 16 ignored |

## Test changes

None.

## Not verified, open points

- ngspice not run (not installed here); reference is the operating point, as in the ticket.
- The 0.1 mA case is still slow for its size: the inductor current keeps `abstol=1e-12` and also
  reaches its rounding at small steps. With `abstol=1e-9` both cases take 2 s to 3 s.
