# 332 - Summary

- Result: `examples/esp32-demo` and its test follow the boot time of the current emulator: step at 58 ms, run to 80 ms.
- Merged into: dev, in one batch (223, 245, 331, 332). Version impact: Z.
- Last complete progress: commit `dab85671`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-30, Henry | A ([decision](../../../decisions/closed/2026-12-25-332-esp32-demo-boot-time.md)) | the firmware starts at 53 ms since emu#053 and emu#052 |
| 2026-12-30 | `duration_ms` in `expected.json` stays | wall time of the reference run, no test compares it |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `dab85671` (batch 223, 245, 331, 332; Linux, local) | 4325 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, pass in CI), 24 ignored |
| CI 52798743711 at `dab85671` | Linux, Windows, cargo deny: success |
| C1 `--test esp32_demo -- --ignored --test-threads=1`, real firmware, emulator of emu#094 on emu `dev` | 3 passed |
| C2 the same with the old circuit | `c01_c03_c05_demo_firmware` fails |

## Test changes

TC-332-1, see [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md). No value, no `.check` limit and no test limit changed.

## Open points

- C1 ran with the emulator that has the clock fix of emu#094. The CI job "Emulators" of lohuwika-emu runs it with emu `dev`.
