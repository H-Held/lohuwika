# 019 - Progress output `--progress=json` with pattern and cache info

- Status: in-progress
- Difficulty: medium (new output channel, schema, monotonic and valid lines; hook into the transient loop)
- Task: ENG-18 (progress part only; sweeps, Monte Carlo and fault injection stay open)
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/019-progress-json-patterns
- Merge into: dev
- Needs: LoHuWiKa#018: pattern detection (`PatternReport`) on `dev`
- Related: LoHuWiKa#008 (threads, same loop), LoHuWiKa#031 period cache (fills the `cache` fields later), lohuwika-studio (reads the lines)
- Decision: none
- Version impact: Y

## Goal

`lohuwika-studio` shows run progress. `lohuwika run` has no `--progress` yet; only
`lohuwika route` has `--progress text|json` (`route_cmd.rs`). This
ticket adds it to `run` with progress fields from ENG-18 and the detected pattern
information from LoHuWiKa#018. It also fixes the schema for cache hits of the
future period cache (ENG-14): fields exist now, values stay zero and
`enabled` false until ENG-14.

## Findings (2026-12-17)

Measured 2026-12-16 on a Ryzen 9 9900X3D (2 x 6 cores), Windows 11, release build, with the
compiled solver of 162. 25 long circuits, remaining time estimated as in R2
(elapsed share of simulated time):

| Simulated time done | estimate / real, 80 % of the circuits | worst |
|---|---|---|
| 1 % | 0.29 to 4.8 | 0.06 to 8.3 |
| 5 % | 0.63 to 1.78 | 0.17 to 2.4 |
| 20 % | 0.88 to 1.16 | 0.70 to 1.29 |

- So `eta_s` from 1 % on (R2) is a guess. Suggested: from 5 % on, and an extra field `eta_quality` (`rough` below
  20 %, then `good`).
- Before the start only a lower limit is known: `tstop / tmax` steps. Real number of steps: 1 to 25 times more.
- "With or without compiling" needs no estimate: translating costs at most 1.9 ms, see 162.
- With 162 the loop exists twice: counters in both, or behind a common observer (018).

## Requirements

- R1: `lohuwika run --progress=json` writes one JSON object per line to
  stderr (CSV on stdout/file unchanged). Like `route`, both `--progress json` and `--progress=json` are accepted. `--progress=none` (default) writes nothing. Other
  values: usage error. `--progress-interval <seconds>` (wall time, default 0.5, > 0).
- R2: Line `progress`: `{"schema":1,"event":"progress","wall_s":..,"t":..,"t_stop":..,
  "fraction":..,"steps":..,"rejected":..,"newton_iters":..,"eta_s":..,"patterns":{..}}`.
  `fraction = t/t_stop`; `eta_s` = `wall_s*(1-fraction)/fraction` after `fraction` >= 0.01 and
  `wall_s` >= 1, else `null`.
- R3: Lines are valid JSON (parsed in tests with `serde_json`), `t`, `steps`, `rejected`,
  `newton_iters`, `wall_s` never decrease from line to line; `fraction` in [0, 1].
- R4: First line (`"event":"start"`) with `t_stop`, circuit counts (nodes, elements) and the version;
  last line `"event":"done"` with `status` (`ok` or `error`), totals, and the final `patterns`. On error
  the last line has `"status":"error"` and `"code"`, `"message"`.
- R5: `patterns` object: `{"enabled":bool,"probe":str|null,"status":"off"|"searching"|"settled"|"not_settled"|"no_pattern",
  "period_s":num|null,"settled_at_s":num|null,"edges_seen":int,"cycles_compared":int,
  "cache":{"enabled":false,"hits":0,"misses":0,"recomputed":0,"dropped":0}}`. `enabled` is true when `--steady`
  (LoHuWiKa#018) is given; then the detector state is reported live (`searching` until it has enough edges). Without
  `--steady`, `patterns.enabled` is false, `status` is `off` and the other fields are `null` or 0.
- R6: Progress output never changes the result: CSV bit-identical with and without `--progress=json`; cost below
  1 % of run time on `bench_rc_ladder_100` (median of 5, release).
- R7: Schema documented in new file `docs/integration/PROGRESS_JSON.md` (fields, units, types, stability rule:
  fields are only added; `schema` rises on breaking change).

## Edge cases and errors

Codes E0340-E0349 reserved (assumed).

- E0340 `--progress: unknown mode '<m>' (use none or json)` (exit 2, usage).
- E0341 `--progress-interval must be > 0` (exit 2).
- Closed stderr (broken pipe): the run continues, no panic, no error exit.
- Very short run (< interval): at least `start` and `done` lines.
- Simulation error mid-run: `done` with `status` `error`, exit code as without the option.
- `t_stop` unknown/0: `fraction` null, `eta_s` null.

## Affected areas

- `crates/lohuwika-cli/src/lib.rs`: options, writer; `crates/lohuwika-core/`: counters (steps, rejected, Newton iterations) exposed read-only.
- `docs/integration/PROGRESS_JSON.md` (new), `docs/TASKS.md` row ENG-18 (note "progress done"), `CHANGELOG.md`, explain texts E0340, E0341.

## Out of scope

- Sweeps, Monte Carlo, fault injection, worker report (rest of ENG-18).
- The period cache itself and its numbers (ENG-14): fields stay 0.
- Studio display (other repository).
- Waveform streaming.

## Decisions and assumptions

- 2026-12-03: stderr as channel, JSON lines (assumed; stdout is the CSV).
- 2026-12-03: `schema` 1; field names above are the contract for lohuwika-studio (assumed, to be confirmed by Henry when studio reads it).
- 2026-12-03: ETA by linear extrapolation of wall time over simulated time (assumed).
- 2026-12-03: the `cache` fields get real values with LoHuWiKa#031 (`enabled` true, hits, misses, recomputed, dropped, plus `skipped_periods`); until then they stay 0.
- 2026-12-21: option form aligned with `route` (space and `=` form). Values stay `none|json` with default `none`: `run` prints no progress text today (assumed).
