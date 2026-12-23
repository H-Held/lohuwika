# 031 - Period cache

- Status: in-progress
- Difficulty: expert (state quantisation, linear correction, guard recomputation; approximate by design)
- Task: ENG-14
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/031-period-cache
- Merge into: dev
- Needs: LoHuWiKa#029: stepwise engine; LoHuWiKa#030: shooting with `Phi`; LoHuWiKa#018: pattern detection; LoHuWiKa#019: progress JSON
- Related: LoHuWiKa#008
- Decision: none
- Version impact: Y

## Goal

Long periodic runs (seconds of PWM) repeat nearly the same period many times.
Do not simulate every repeat step by step. **The cache is approximate by
design: results are within a tolerance, NOT bit-identical to a full run.**
Henry wants this for recurring cycles.

## Findings (2026-12-17)

- Factors of the matrix repeat too rarely to be worth a cache (below 3 % in 18 of 25 circuits, details in 018). Only whole
  periods are worth it.
- The compiled solver (162) makes a period cheap: 1 to 40 us per step. The acceptance "3 times faster" (R6) must
  be measured against it, not against the general solver.
- Exact reuse of a whole unchanged run is another ticket: 166.

## Requirements

- R1: Hit-rate study first (measured go/no-go): log the state at each rising edge of the clock net (#018), quantise `q * (abs_tol + rel_tol*|x_i|)` with q in {1, 3, 10}, count hits with and without linear correction on 1 s PWM and 30 s astable circuits. Result table in `SUMMARY.md`. **If the hit rate in the settled part is below 30 % for the best q, the cache is deferred**: only the study and the disabled option are merged, status of ENG-14 set to `deferred`, R2-R5 not delivered (the cache fields stay `enabled:false`). This decision is measured, not assumed.
- R2: `lohuwika run --period-cache [--cache-q <1|3|10>] [--cache-guard <fraction>]` (needs `--steady <probe>`). Cache keyed by event sequence and fast states; entries hold end state, `Phi` (#030), events and peaks. Linear correction `x_end ~ x_end_cache + Phi (x_start - x_start_cache)` for drifting states. Free-running oscillators use their own edges as window bounds; phase error reported.
- R3: Guard recomputes a share (`--cache-guard`, default 0.05) of hits by real simulation; deviation above tolerance drops the entry.
- R4: Skipped periods appear in the CSV as interpolated/replayed samples flagged by header comment `# cache: periods <a>..<b> replayed`; peaks (min/max per period) are kept.
- R5: Progress JSON of #019: `patterns.cache` = `{"enabled":true,"hits":..,"misses":..,"recomputed":..,"dropped":..,"skipped_periods":..}` (field `skipped_periods` added; fields only added, schema 1 stays). `enabled` false when option off or study deferred.
- R6: Acceptance (approximate): 1 s of a PWM test circuit and 30 s of an astable multivibrator, each against a full reference run at 100 sample points: error <= profile tolerance (`reltol` 1e-3, `abstol` 1e-6; peaks 2e-3). For the free-running astable the samples are compared at the same offset from the matching rising edge of the probe; the phase error is checked on its own (<= 1 % of the period). Runtime recorded; cache run at least 3x faster in the PWM case or the ticket reports why not.

## Edge cases and errors

Codes E0370-E0379 reserved (assumed).

- E0370 `--period-cache needs --steady <probe>`.
- E0371 `--cache-q must be 1, 3 or 10`; `--cache-guard` outside (0, 1]: `E0372 --cache-guard must be in (0, 1]`.
- W0370 `period cache: guard deviation <d> exceeds tolerance, entry dropped` is a warning, not an error.
- Circuit never settles (#018 `not_settled`/`no_pattern`): cache stays off, W0371 `period cache: no recurring pattern, running without cache`, exit 0.

## Affected areas

- `crates/lohuwika-core/src/`: new `period_cache.rs`; `crates/lohuwika-cli/src/lib.rs`; `docs/integration/PROGRESS_JSON.md` (new fields); explain texts; `CHANGELOG.md`; `docs/TASKS.md` row ENG-14.

## Out of scope

- Parallel-in-time, cache across runs (disk), cache for non-periodic circuits.

## Decisions and assumptions

- 2026-12-03: Henry confirmed: cache results within tolerance, not
  bit-identical.
- 2026-12-03: `skipped_periods` added to the cache object (assumed).
- 2026-12-03: guard share default 0.05 (assumed).
- 2026-12-21: C14 compared point by point in time, which a 1 % phase error cannot pass at a flank; now edge-aligned. C15 demanded a differing sample and failed a more exact cache; replaced by a checker test.
- 2026-12-21: invalid option values give exit 2 like every other option (`--jobs 0`: E1052, exit 2).
