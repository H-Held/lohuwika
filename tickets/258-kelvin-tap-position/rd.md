# 258 - Kelvin check: depth of the tap is wrong for bent tracks and lower layers

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: cleanup 254
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/258-kelvin-tap-position
- Merge into: dev
- Needs: none
- Related: 085, 254
- Decision: none
- Version impact: Z

## Goal

The check takes the first corner of a track inside of the pad as the tap. A track that goes too deep passes when it has a corner or an arc near the edge of the pad. With through-hole pads and sense tracks on the lower layer it takes the centre of the pad and reports a false finding.

## Requirements

- R1: the tap is the end of the track inside of the pad, whatever corners it has on the way.
- R2: same result for the same tracks on every layer of a through-hole pad.
- R3: `--suggest` proposes net ties only when each shunt pad has exactly one.

## Affected areas

- `crates/lohuwika-layout/src/kelvin.rs`, `src/copper.rs`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 254; a cleanup does not fix bugs.
