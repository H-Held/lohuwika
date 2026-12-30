# 026 - Summary

- Result: `lohuwika-mcp` shows live what happens on the open KiCad board: `watch` for the human, `activity_subscribe` and
  `activity_read` for the AI (only with `--share-activity`), a day log (only with `--log-activity`).
- Merged into: dev. Version impact: Y.
- Last complete progress: commit `2a3ab14f`.

## What changed

- `crates/lohuwika-mcp/src/activity/`: poller (200 ms), difference to the last poll, stream with 1000 events, day log. Docs:
  [mcp.md](../../../docs/api/mcp.md), section "Activity stream and log".

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | own error -32020 `activity_off` | the numbers below were taken |
| 2026-12-26 | times in UTC | no date crate |
| 2026-12-30 | takeover of the lock on Dennis's explicit order, pushed work kept | the session of the old lock had ended |
| 2026-12-30 | KiCad is asked only while the lock file of the board exists | a request after the event loop of KiCad 10 makes its process hang for ever (seen with 10.0.8, same code in 10.0.9) |
| 2026-12-30 | rejected: ask less often; take no answer as the end | the hang gets rarer, not impossible; `watch` ends, KiCad still hangs |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `2a3ab14f` (Linux, local, batch with 025) | 4415 passed; 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, run in CI); 25 ignored |
| CI [52854573062](https://github.com/H-Held/lohuwika/actions/runs/52854573062) at `2a3ab14f` | Linux, Windows, cargo deny: success |

Real KiCad 10.0.8 on Linux, 2026-12-30, virtual screen, mouse and keys by `xdotool`, not by hand:

| Check | Result |
|---|---|
| C3, C4, C5, C7, C11, C12, C14, C18, C19 | pass |
| C13 | 20 of 20 drags, median 177 ms, 151 to 241 ms, while all tests ran on the machine |
| C17 before the fix | 3 of 3 fail: the KiCad process hangs, `watch` never ends. Without polling 3 of 3 end |
| C17 after the fix | 8 of 8 pass; also with unsaved changes, the project manager alone and with open editors |

C6, C8, C15, C16, C20, C21: tests with a fake KiCad (`mcp/activity`). All others have such a test too.

## Test changes

- TC-026-1: tool list of `c1_initialize_and_tools_list` has `activity_subscribe`, `activity_read` (R4).

## Open points

- Windows with a real KiCad: LoHuWiKa#334.
- Any tool request can still hit a KiCad that quits at that moment. The cause is in KiCad 10; its `master` is changed. Named in the docs.
- Another board outside of a project can take 10 s to be seen after the last one was closed.
- `tests/activity_fake` could use `tests/common/nng.rs`.
