# 370 - Bug: `.hb` refuses circuits with a delayed `wifi` or `rfam` source

- Status: in-progress
- Difficulty: easy (one maximum, one message)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#365)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/370-hb-delayed-sources
- Merge into: dev
- Needs: none
- Related: 083, 365
- Decision: none
- Version impact: Z

## Goal

`V1 in 0 wifi(amp=5 burst=0.3m duty=30 delay=30m)` with a diode and `.hb 1k 40` ends with E1157 (`the circuit does not stay in the steady state found: after 20 periods of a transient in differs by 100 %`). Without `delay` it works. Reproduced on 2026-12-30 (finding 083-1). Cause: the check transient (`hb/stability.rs`) starts when the delays of ordinary sources are over, and does not know the delay of these two. Two messages of `.hb` are also wrong or missing: `SIN(0 5)` without a frequency gives `invalid sine parameters` (083-3), and nothing tells that tables of ferrite beads are not used, as a transient does (083-2; the docs say it).

## Requirements

- R1: `.hb` with a delayed `wifi` or `rfam` source gives the same table as without the delay.
- R2: A circuit that really leaves the steady state still gives E1157.
- R3: `SIN` without a frequency next to `.hb` gives E1153 and names the missing frequency.
- R4: A part with tables that `.hb` does not use gives a warning.
- Positive and negative test for every requirement.

## Edge cases and errors

- See the requirements.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/hb/stability.rs`, `crates/lohuwika-spice/src/import/sources.rs`, `crates/lohuwika-spice/src/import/mod.rs`, tests, `docs/api/hb.md`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 365 (own tickets 366 to 373).

## Decisions and assumptions

- 2026-12-30: created by cleanup 365. Report: `docs/reviews/2026-12-30-365-cleanup.md` (on `dev` when 365 is merged).
