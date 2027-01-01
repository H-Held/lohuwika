# 410 - Summary

- Result: review of 361, 364, 398, 408, 409 and the Linux part of 334: two small bugs (ticket 411); 8 places cleaned up without change of behaviour, 5 new tests. Report: [2027-01-01-410-cleanup.md](../../../docs/reviews/2027-01-01-410-cleanup.md).
- Merged into: dev. Version impact: none.
- Last complete progress: commit `9e99c562`.

## Decisions

| When | What | Why |
|---|---|---|
| 2027-01-01 | unit tests in `src/` not touched | locked by #392 |
| 2027-01-01 | 4 % more time on one board accepted | no additional work in the code; the arrangement of the compiled code is the likely reason |

## Tests

New: `the_prepreg_flows_around_inner_copper` (fails with a swapped condition), `an_arc_counts_by_its_length`,
`many_places_without_a_plane_are_cut_short`, `a_plane_without_a_net_is_named`, `a_neighbour_that_is_not_selected_is_one_node`.
suite50 with one and all cores: same bytes (100 of 100). Board with 150 traces: same bytes, 4.19 s before, 4.34 s after (median of 6).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `9e99c562` (Linux, local; one batch with 410, 411) | 4745 passed, 35 ignored; 4 browser tests of `field` fail, no browser here |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check` | ok |
| CI 53061800366 at `9e99c562` | Linux, Windows, cargo deny: success |

## Test changes

None.
