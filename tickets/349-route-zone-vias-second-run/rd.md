# 349 - Bug: `route --zone-vias` adds a second via on a second run

- Status: in-progress
- Difficulty: medium (search distance and a test board)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/349-route-zone-vias-second-run
- Merge into: dev
- Needs: none
- Related: 240, 329
- Decision: none
- Version impact: Z

## Goal

`post.rs` skips a pad only when a via of its net is within `2 * clearance` of the pad edge, but the search may place the via up to `clearance + ZONE_VIA_EXTRA` (1.6 mm with the default 0.6 mm). If the inner ring is blocked, a second run does not see the first via and adds another one. `docs/api/route.md` says a second run adds nothing. Found by reading in cleanup 329 (finding 240-1). Confirm with a test first.

## Requirements

- R1: a second `--zone-vias` run on its own output adds no via, also when the via had to go to the outer ring.
- R2: a pad without a via of its net in reach still gets one.
- Positive and negative test for every requirement.

## Edge cases and errors

- Board without room: unchanged error.

## Affected areas

- `crates/lohuwika-route/src/post.rs`, `crates/lohuwika-route/tests/post.rs`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
