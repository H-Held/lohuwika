# 245 - Summary

- Result: `kcl_diode_bridge` and `kcl_ideal_switch` run again without `#[ignore]`. The KCL limit has a term for double rounding.
- Merged into: dev, in one batch (223, 245, 331, 332). Version impact: none.
- Last complete progress: commit `eabe2b40`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-30, Henry | limit + `4 · eps · Gv`, `Gv` = largest G · v of the whole circuit ([decision](../../../decisions/closed/2026-12-22-245-kcl-limit.md)) | the error at ground is the sum of the errors of all nodes |
| 2026-12-30 | G only from R and C (`1 / R`, `2 C / h`, `C / h`) | without diodes, transistors and switches the limit is tighter, and all six circuits pass |

## Result per circuit

| Circuit | Largest error / limit | Wrong signs above 1 nA not found |
|---|---|---|
| `rlc` | 0.005 | 0 of 9490 |
| `diode_bridge` | 0.695 | 0 of 10076 |
| `mos_switch` | 0.047 | 0 of 14572 |
| `ideal_switch` | 0.138 | 4 of 2930: `r1`, `s1` with 2.4 nA in the one step of 1e-14 s after the switch event |
| `transformer` | below 0.001 | 0 of 5844 |
| `opamp` | below 0.001 | 0 of 6047 |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `dab85671` (batch 223, 245, 331, 332; Linux, local) | 4325 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, pass in CI), 24 ignored |
| CI 52798743711 at `dab85671` | Linux, Windows, cargo deny: success |

## Test changes

TC-245-1 (limit, two skips removed), see [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md). Protected files `tests/oracle/limits.txt` and
`tests/oracle/README.md` changed only by this term.

## Open points

None.
