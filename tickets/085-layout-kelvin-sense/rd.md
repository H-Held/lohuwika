# 085 - Layout tool: Kelvin sense check for shunts (tap position, symmetry, sense pair)

- Status: in-progress
- Difficulty: hard (tap point from net ties and tracks, edge geometry, pair metrics on real tracks)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/085-layout-kelvin-sense
- Merge into: dev
- Needs: none (032 done)
- Related: LoHuWiKa#086 (error in percent from `layout dc`), LoHuWiKa#033 (same pad and track graph), LoHuWiKa#042 (MCP gets the tool through the tool list), autorouter note `NOTIZ_2026-12-09_ticket-rust-autorouter.md` in the LoHuWiKa root folder (no ticket yet; router must keep this rule)
- Decision: none
- Version impact: Y

## Goal

Current shunts measure wrong when the sense taps sit in the wrong place.
Rule (Henry 2026-12-09, source: video "Kelvin connection", youtube.com/watch?v=RnZk9kaUJ9w):
sense traces leave **from the middle of the inner edges** of both shunt pads,
**symmetric**, then run **close and parallel**. Never tap further out on the
pad or on the current track: 2 mm offset gave +41 % error in the video.
4-terminal shunts are best practice. Tool checks every shunt of a board
against this rule. Found during layout of Lichtsteuerung v1.3 (4 shunts).

## Requirements

- R1: Config `[[kelvin]]`: `name`, `shunt` (`REF`), optional `sense` (two
  pads `REF.PAD` where the sense signal starts, for example net tie pads
  `["NT3.2", "NT4.2"]`), optional `meas` (two pads at the measuring IC, for
  example `["U14.1", "U14.2"]`), optional limits `center_tol` (fraction of
  edge length, default 0.15), `max_gap_mm` (default 1.0),
  `max_length_diff_mm` (default 2.0), `max_pair_area_mm2` (default 10.0).
  Groups as in LoHuWiKa#032 R3.
- R2: Command `lohuwika layout kelvin <board> [--config] [--group] [--json] [--suggest]`.
  Listed in `lohuwika layout` help and in E0706 tool list.
- R3: Tap point per shunt pad. Net tie footprint (KiCad `net_tie_pad_groups`)
  overlapping the shunt pad: tap = centre of the overlap area. Track of
  another net cannot touch the pad, so without net tie: tap = end point
  inside the pad of the track that leads to the `sense` pad on copper of the
  shunt net (shortest path, as LoHuWiKa#033 R2). 4-pad shunt footprint: taps =
  the 2 pads not carrying the current (the 2 pads whose net reaches `meas`);
  R4 is skipped, R5 and R6 apply.
- R4: Position. Inner edge = pad edge facing the other shunt pad. `offset` =
  distance of the tap from the edge middle along the edge, divided by edge
  length. `depth` = distance of the tap from the inner edge into the pad, mm.
  Finding `kelvin_tap_position` when `offset > center_tol` or `depth > 0.5 mm`:
  `shunt <ref> pad <n>: tap <offset_pct> % off the inner edge middle, <depth> mm inside (limit <tol_pct> %, 0.5000 mm)`.
- R5: Symmetry. Finding `kelvin_asymmetric` when the two taps differ by more
  than `center_tol` in offset (signed, mirrored about the shunt axis):
  `shunt <ref>: taps not symmetric (<o1> % / <o2> %)`.
- R6: Sense pair from taps (or `sense` pads) to `meas` pads, on copper of the
  two sense nets: length of each path, length difference, mean gap (mean
  distance of points every 0.1 mm on the shorter path to the other path),
  enclosed area between the paths (polygon path1 + reversed path2, shoelace).
  Findings `kelvin_pair_gap`, `kelvin_pair_length`, `kelvin_pair_area` when
  above the limits, message `shunt <ref>: sense pair <quantity> <value> exceeds <limit>`.
  Without `meas`: R6 is skipped, warning `shunt <ref>: no meas pads; sense pair not checked`.
- R7: Shared copper. A `sense` pad on the same net as a current pad of the
  shunt and without net tie or own track: finding `kelvin_shared_net`:
  `shunt <ref>: sense pad <p> is on current net <net>; tap position unknown, use a net tie or a 4-terminal shunt`.
- R8: `--suggest`: list footprints whose value parses as resistance
  ≤ 0.1 Ω (`5m`, `0R005`, `0.005`, `5mR`, `5 mΩ`) or whose footprint has 4
  pads and "Kelvin" or "4-terminal" in the name, with nets and net tie pads
  touching them, as TOML `[[kelvin]]` blocks ready to paste.
- R9: JSON (`--json`) per `docs/api/layout.md`: `results` list per shunt
  `{name, shunt, taps: [{pad, x_mm, y_mm, offset_pct, depth_mm}], pair: {len1_mm, len2_mm, diff_mm, gap_mm, area_mm2} | null, ok}`,
  worst first. Compare with baseline (LoHuWiKa#032 R6): smaller offset, gap,
  diff, area = `better`.
- R10: Doc `docs/layout/kelvin.md`: the rule with a sketch (ASCII is enough),
  the source, why the error grows (current crowding in the pad and track),
  and how to fix every finding.

## Edge cases and errors

- `shunt` not 2 or 4 copper pads: `error E0740: kelvin '<name>': shunt <ref> has <n> pads; need 2 or 4`, exit 1.
- `sense` or `meas` not exactly 2 pads: `error E0741: kelvin '<name>': <key> needs exactly 2 pads`, exit 1.
- Unknown ref or pad: E0703 (existing).
- Tap not found (no net tie, no track to `sense`): finding `kelvin_no_tap`: `shunt <ref> pad <n>: no sense tap found`. Other shunts still checked.
- Pads of different size or rotated shunt (any angle): inner edge from pad geometry, not from footprint angle.
- Board without `[[kelvin]]` and without `--suggest`: warning `no kelvin entries in config; try --suggest`, exit 0.
- Board file is never written.

## Affected areas

- `crates/lohuwika-layout/src/kelvin.rs` (new), `config.rs` (`[[kelvin]]`), `lib.rs`, `json.rs`.
- `crates/lohuwika-cli/src/lib.rs`: tool `kelvin`, help, E0706 list.
- `crates/lohuwika-layout/tests/kelvin.rs`, fixtures in `crates/lohuwika-layout/tests/fixtures/`.
- `docs/api/layout.md` (codes E0740, E0741, JSON), `docs/layout/kelvin.md` (new), `CHANGELOG.md`.

## Out of scope

- Error in percent (LoHuWiKa#086). Current flow, field solver.
- Changing the board. Autorouter. KiCad plugin of KICAD_Erweiterung (board there is paused).
- Voltage divider taps and converter feedback taps: geometry rule differs; LoHuWiKa#086 R5 covers them by voltage error.

## Decisions and assumptions

- 2026-12-09: Henry: Kelvin rule as ticket in LoHuWiKa, "überall einbauen". Split: geometry check here, error in percent from `layout dc` in LoHuWiKa#086.
- (assumed) `center_tol` 0.15 of edge length and `depth` 0.5 mm: inner-edge middle with normal net tie size. Reversible by config.
- (assumed) Pair limits 1.0 mm gap, 2.0 mm length difference, 10 mm² area: typical INA layouts in TI app notes stay below. Reversible by config.
- 2026-12-21: `gap_mm` of the good fixture: lead-in 2.1 mm with mean distance 1.55 mm plus 6.0 mm at 0.5 mm = (2.1 · 1.55 + 6.0 · 0.5) / 8.1 = 0.772 mm (below `max_gap_mm` 1.0; computed, not measured). 0.5 mm is not reachable with taps 4.7 mm apart. R6 unchanged.
