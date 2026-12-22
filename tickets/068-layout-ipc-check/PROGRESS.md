# 068 - Progress

- State: done on the branch. Next: CI green, then merge.
- How: `dc/ipc.rs` adds the flow of the cell faces between both sides of a cut across the track.

## Decisions and assumptions

- 2026-12-22: the cut moves along the segment when a pad, via or area covers the centre. Reason: they are ideal conductors, the solution has no flow inside them. A stitching via must not hide a track.
- 2026-12-22: segments on copper without a sink are not listed. They carry no current.
- 2026-12-22: `--delta-t` without `--ipc-check` is a usage error, like `--strict`.
- 2026-12-22: E0960 is free (no use in code or docs).
- 2026-12-22: 4 decimals in the finding text, as in the JSON.

## Tests

- `cargo test -p lohuwika-layout --test dc_ipc`: 7 passed; 0 failed.
- `cargo test -p lohuwika-layout --test dc`: 19 passed; 0 failed (036 unchanged).
- `cargo test -p lohuwika-cli --test layout_cli`: 10 passed; 0 failed.
- C1 by hand: 42.393 mil², 0.78144 mm for 2 A, 10 K, 35 µm, outer layer (separate calculation).

## Test changes

- TC-068-1: `E0960` in the expected code list of `doc_covers_the_dc_tool_and_its_codes`.

## Open problems

None.
