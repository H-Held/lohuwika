# 331 - Summary

- Result: netlists take `K<name> <L1> <L2> <k>` and `F<name> <n+> <n-> <vsense> <gain>`, also in subcircuits, with `.param` and `.step`
  ([docs](../../../docs/api/coupled-and-current-controlled.md)). Largest deviation from ngspice 47: 0.096 %, limit 1 %.
- Merged into: dev, in one batch (223, 245, 331, 332). Version impact: Y.
- Last complete progress: commit `dab85671`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-25 | K and F are mapped after all other elements | they may name later elements, as in ngspice; other netlists keep their devices |
| 2026-12-25 | more than two inductors in one K line: E1456. `\|k\| = 1` is refused as `\|k\| > 1` (E1451) | one K line per pair works; the core refuses 1 (singular matrix) |
| 2026-12-25 | F senses only independent V sources | as ngspice |
| 2026-12-30 | error codes E1450 to E1459 instead of E1480 to E1489 | 178 took E1480 and up |
| 2026-12-30, Henry | B: the golden file stays; the test takes out exactly the line about `k1` and fails if it is missing ([decision](../../../decisions/closed/2026-12-25-331-basic-golden-k-line.md)) | the C++ program did not know K |

Rejected: a new core API for F (`controlled_source` is enough); K with three or more inductors (no check for a positive definite matrix).

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `dab85671` (batch 223, 245, 331, 332; Linux, local) | 4325 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, pass in CI), 24 ignored |
| CI 52798743711 at `dab85671` | Linux, Windows, cargo deny: success |
| one circuit with K and F in `.tran`, `.ac`, `.hb`, `.pz` and with `reduce=1` | same voltage in all: 0.68349 V, -3.3052 dB, 0.68350 V |

## Test changes

TC-331-1 to TC-331-7, see [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).

## Open points

- `import asc` still turns `K` lines into comments ([import-asc.md](../../../docs/api/import-asc.md)). It was not part of 331.
- 362 can start.
