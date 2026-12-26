# 240 - Progress

Updated: 2026-12-26 14:50 UTC

## State

All four steps implemented (`crates/lohuwika-route/src/post.rs`), CLI options, docs, tests C6 to C14 pass (own check and KiCad 10.0.9 DRC).

## Next step

fmt, clippy, deny; KiCad DRC tests; full test run; merge.

## Decisions and assumptions

- 2026-12-26: takeover. The session with lock 20261226T085210Z-6e648e56 ended about 09:00 UTC. Dennis ordered the takeover; new lock 20261226T134451Z-52dadc26. Its unpushed commit 73cdcddf (KiCad tests in the fast class) is checked and kept.

- 2026-12-26: Henry's prototype has no post steps (only PathFinder). Own design, recorded in `docs/api/route.md`.
- 2026-12-26: a post step option skips routing: the steps work on the input board and write `--out`.
- 2026-12-26: KiCad 10.0.9 `kicad-cli` from a local package extract on this machine (no install); used for the KiCad DRC checks via `KICAD_CLI`.

- 2026-12-26: own check cannot see connections through zones on routing layers (it knows only plane zones); tests of `post.kicad_pcb` use the clearance part (`own_clearance`), connectivity comes from the KiCad DRC with refill.
- 2026-12-26: defaults `stitch_pitch_mm` 2.5, `shield_pitch_mm` 1.5, `shield_net` GND, shield pair at most 5° and 5 mm apart (assumed, typical values).
- 2026-12-26: zone vias and pullback that cannot place a via give exit 3 with the list; stitching and shield skip points without room (normal).
- 2026-12-26: new fixtures `post`, `pullback` by `make_boards.py` (pads drawn in the script: no KiCad footprint libraries here).

## Ideas

## Rejected approaches

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-route --test post` | 13 passed |
| `KICAD_CLI=... cargo test --release -p lohuwika-route --test kicad_drc -- --ignored` | 8 passed (4 new) |
| `cargo test --release -p lohuwika-cli --test route_cli --test test_pairs` | 10 passed; 3 passed |

## Test changes

None.

## Open problems
