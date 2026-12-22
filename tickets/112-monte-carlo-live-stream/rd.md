# 112 - Monte Carlo live: results and statistics as a stream while the runs go

- Status: in-progress
- Difficulty: hard (stable running statistics in parallel runs, stream format shared by Studio and the KiCad fork)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/112-monte-carlo-live-stream
- Merge into: dev
- Needs: none (063 done)
- Related: 113 (live while placing), studio#022 (live view), eda#007 (panel in KiCad), 019 (progress JSON)
- Decision: none
- Version impact: Y

## Goal

Henry wants to watch a Monte Carlo analysis grow, not wait for the end:
histograms, yield and worst runs update after every run, in Studio and in
KiCad.

## Requirements

- R1: `lohuwika run --mc <n> --live <target>`; target `stdout` (JSON lines),
  `file:<path>` (JSON lines, appended), or `tcp:127.0.0.1:<port>` (local
  only). Without `--live` nothing changes.
- R2: After each finished run one line `{"kind":"mc_run","run":<k>,"seed":<s>,"values":{<element>:<value>},"meas":{<name>:<value>},"checks":{<name>:"pass|fail"}}`.
- R3: Every 250 ms (and at the end) one line `{"kind":"mc_stats","done":<k>,"total":<n>,"meas":{<name>:{"min","max","mean","sigma","hist":{"edges":[...],"counts":[...]}}},"yield":<0..1>,"worst":[{"run","check","margin"}]}`
  with 20 histogram bins over the running min..max; running mean and σ by
  Welford's method.
- R4: Final `mc_stats` equals the statistics of the normal `--mc` output (063)
  exactly (same numbers as text).
- R5: The stream format is documented in `docs/api/live.md` with a version
  field `{"kind":"hello","live_version":1}` as the first line.
- R6: A slow or disconnected TCP reader never slows the runs: lines are
  dropped for that reader, a final notice counts the dropped lines.

## Edge cases and errors

- Run that fails: its `mc_run` line has every check `fail` and `"error":"<engine code>"`; the stream continues.
- Port in use: exit 1, `error E1410: cannot open live port <p>: <os reason>`.
- Non-local TCP address: exit 2, `error E1411: --live tcp accepts only 127.0.0.1 or ::1`.
- `--live` without `--mc` or `--step`: exit 2, `error E1412: --live needs --mc or --step`.

## Affected areas

- `crates/lohuwika-cli` (run options), MC runner of 063, `docs/api/live.md`, `CHANGELOG.md`.

## Out of scope

- The views (studio#022, eda#007). Live layout checks (113).

## Decisions and assumptions

- 2026-12-11: Local TCP only, no authentication needed (assumed; same machine).
- 2026-12-11: E1410 to E1419 reserved (assumed).
