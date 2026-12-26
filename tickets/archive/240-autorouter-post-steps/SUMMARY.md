# 240 - Summary

## Result

- Post steps of `lohuwika route` on an existing board, without routing (R4, R5):
  `--via-pullback`, `--zone-vias`, `--shield <victim>,<aggressor>`, `--stitch <net>`;
  alone or together (order pullback, zone vias, shield, stitch). Code:
  `crates/lohuwika-route/src/post.rs`; format: `docs/api/route.md#post-steps`.
- Every new or moved via and new track passes the exact own check (`check::violations`)
  against the board and the copper added before, lies inside the outline, keeps the net
  clearance (zone vias: rework clearance) from every pad edge.
- Config `[route.post]`: `stitch_pitch_mm` 2.5, `zone_via_clearance_mm` 0.6,
  `shield_pitch_mm` 1.5, `shield_net` GND. E1365 `net '<n>' has no zone` (exit 2),
  `route: nothing to do` (exit 0), unplaced zone via or pullback: exit 3 with the list.
- New fixtures `post.kicad_pcb`, `pullback.kicad_pcb` (`make_boards.py`, KiCad 10.0.9).

## Decisions

- 2026-12-26: takeover by a new session of Dennis's AI (Dennis's order); the old session ended about 09:00 UTC.
  Its unpushed commit `73cdcddf` (KiCad tests in the fast class) was checked and kept.
- 2026-12-26: Henry's prototype (`reference/` of 107) has no post steps. Own design.
- 2026-12-26: any post step option skips routing; the result goes to `--out`. Reason: R5 (each
  step alone on an existing board); route first, then run the steps.
- 2026-12-26: stitch lattice on board coordinates (i · p, j · p), inside zones of the net on 2
  layers (1 if all zones on one layer). Shield: tracks ≤ 5° and ≤ 5 mm apart, vias on the middle
  line, centred on the common stretch, inside a zone of the shield net.
- 2026-12-26: zone vias only for SMD pads (one copper layer); joined to the pad by a track; a pad
  with an input via of its net within 2 × clearance is skipped (second run adds nothing).
- 2026-12-26: pullback: 16 directions, 0.05 mm steps up to 3 mm; stubs on every layer where the
  via had a pad of its net or a track end; old zone membership kept.
- 2026-12-26: moved vias change only `(at x y)` in the file (text patch); the rest is appended as in 107.
- 2026-12-26: zones on routing layers read only by `post` (`post::zones`); `model.rs` got only the
  public helpers `zone_outline`, `net_name`, `layer_names` (keep shared files small for 108).
- 2026-12-26: own check does not see connections through zones on routing layers; tests on
  `post.kicad_pcb` use its clearance part (`own_clearance`), connectivity from KiCad DRC.
- 2026-12-26: KiCad 10.0.9 `kicad-cli` from a local package extract (no install) via
  `KICAD_CLI`; the 4 new KiCad tests are `#[ignore]` like those of 107, fast class (1.15 to
  1.66 s, release, 3 runs).

## Rejected approaches

- Extend `model::Problem` with all zones: touches the router core shared with 108.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `ef29a927` (dev merged) | 3867 passed, 4 failed, 25 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (`no headless browser: install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER`), no browser on this machine, as in 024, 042, 336 |
| same run: `lohuwika-route --test post`; `lohuwika-cli --test route_cli`, `--test test_pairs` | `ok. 13 passed`; `ok. 10 passed`; `ok. 3 passed` |
| `KICAD_CLI=<kicad-cli 10.0.9> cargo test --release --locked -p lohuwika-route --test kicad_drc -- --ignored` at `ef29a927` | `test result: ok. 8 passed; 0 failed; 0 ignored` (4 new) |
| fmt, clippy, deny, libcheck commands of `docs/TESTING.md` | exit 0; libcheck `checked 63 files: 0 errors, 0 warnings` |
| GitHub Actions `rust` run 51960854704 at `ef29a927` | Linux green, deny green. Windows red: the 4 `project_sidecar` path tests (`c8_wrong_drives_and_stimuli`, `c19_...`, `c20_...`: absolute Windows temp path in the message), same on `dev` (run 51956401538), ticket 337. CI stops at the first failing test binary, so the route tests did not run on Windows. No macOS job. `kicad-drc` job green at `1dbed428`. |

## Test changes

None. `tests/doc.rs` lists E1365 as a new expected code (new code, check unchanged).

## Open points

- Windows and macOS: route post tests not verified (CI stops before them, see Tests).
- `docs/TESTING.md` says "17 tests are `#[ignore]`"; the number is stale on `dev` (25 in this run). Not changed here.
- No task in `docs/TASKS.md` (`Task: none`), so no status change there.
- Own check: zones on routing layers for connectivity (now only KiCad sees them).

## Version impact

Y. Last complete PROGRESS.md: commit `1dbed428`.
