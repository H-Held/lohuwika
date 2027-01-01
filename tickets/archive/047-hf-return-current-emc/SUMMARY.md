# 047 - Summary

## Result

`lohuwika layout field <board> --freq <list> [--view <out.html>]`: per frequency the PEEC current of
049, the magnetic near field |H| above the board and EMC hotspots (`return path`, `slot crossing`,
`layer change`, `near field`), JSON key `hf`. Viewer: selector `potential (DC)` / frequencies, `DC`
toggle, `|H| near field` overlay, hotspot circles, `#test=` commands `view`, `dc`, `near`, `probe`.
New module `nearfield` (Biot-Savart of finite straight segments), `field/emc.rs`, config
`[field] nearfield_mm` (default 1 mm), errors E0943, E0944. `peec` exposes `solve`, `Network`,
`cell_density` inside the crate; `hf` output unchanged. Docs: `docs/api/layout.md`, section
"High frequency (`--freq`, LoHuWiKa#047)". Version impact: Y.

## Decisions

- 2026-12-26: `field` without `--freq` stays the 046 tool. `--freq default` is the default list of R1
  (1 kHz, 1 MHz, 10 MHz, 100 MHz); otherwise the `hf` syntax.
- 2026-12-26: DC of the HF part (R2) = `dc::solve` on the PEEC grid (as `hf` at 0 Hz): DC and
  frequency views compare cell by cell (C11). The 046 potential view stays as first entry.
- 2026-12-26: Near field: each segment a filament on its centre line; plane `nearfield_mm` above the
  top surface of the first copper layer; points = PEEC cell centres; |H| = sqrt(|Hx|²+|Hy|²+|Hz|²)
  of the phasors. Maxima: above all 8 neighbours, not on the border, >= 1 % of the largest (assumed).
- 2026-12-26: Hotspot rules (assumed where the ticket gives no number): carries current = 10 % of the
  largest port current; return path = less than 50 % back within 2 mm (changed 2027-01-01); reference layer = nearest
  other layer with copper under half the samples; samples every grid step, 2 mm from track ends;
  slot = gap of the reference layer with copper before and after; layer change = no via of another
  net within 1 mm (centre to centre) spanning the same layers.
- 2026-12-26: Phase per cell `φ = arg(Jx² + Jy²) / 2` in (−90°, 90°], arrows along `Re(J·e^(−jφ))`.
- 2026-12-26: C1/C2 on the new board `return_detour` (U-shaped track over a plane): on
  `return_paths` 74 % of the DC return is already under the track, C2 cannot hold there. C1 also
  runs on `return_paths`.
- 2026-12-26: E0943 is checked by `field --freq` (`src/field/emc.rs`), not by the config parser, so
  the dc doc test keeps its code list. `--freq ""` now reaches the tool (was CLI usage error exit 2);
  for `hf` it is E0952, exit 1.
- 2026-12-26: Limits in `tests/data/emc_limits.txt`, not in protected `tests/oracle/` (as 049).
- 2027-01-01: Review of the merged state, each fault shown by a test first. "Under the track" = 2 mm of R4 or 3 times the distance to the
  reference layer, whichever is more (assumed): over a full plane the share within ±x is about 2/π·atan(x/distance), so a 3.2 mm
  board gave a false `return path` along the whole track (share 0.38).
- 2027-01-01: Current of a track = segment currents over a line across it (was: one grid slice; 642 instead of 1000 mA on a diagonal track).
- 2027-01-01: Connected tracks count as one (was: every piece below 4 mm skipped). Margin only at free ends, pads and vias of the net.
- 2027-01-01: `layer change`: only vias and plated pads of a return net (net of a filled zone that is the reference of a track with current)
  count; vias of a return net give no entry. Without such a zone every other net counts, as before.
- 2027-01-01: Reference copper without a port: one warning, no `return path` entry. Size guard E0950 also for 0 Hz alone. Legend of the
  viewer shows what is drawn. Board thickness 0 = default thickness, also in `hf`.

## Rejected approaches

- `--freq` without a value as default list: conflicts with E0944 for an empty list.
- DC view of 046 (other grid) for the toggle: no cell-by-cell comparison possible.

## Tests

- eval C1 to C16 in `crates/lohuwika-layout/tests/emc.rs` (18 tests, `c7_c16` in `speed_medium`,
  2.03 s release median of 3; others at most 1.2 s), browser test
  `field::t047_viewer_switches_frequency_dc_and_near_field` (1.4 s), CLI `field_freq_through_the_cli`,
  unit tests in `nearfield.rs`, `field/emc.rs`, doc tests of `segment_h`, `emc::frequencies`.
- C3: 155.571 A/m against 155.573 A/m (closed formula, 1 mm). C4, C16 by temporary code changes
  (reverted): distance not squared fails C3 (236.2 A/m); wall clock in the HTML fails C7.
- Browser tests not run with Chromium locally (none here). Run locally with an Electron 42 wrapper as
  `LOHUWIKA_TEST_BROWSER` (`--dump-dom` stand-in, not committed): all 5 browser tests of
  `--test field` pass (the 4 of 046 and `t047_...`). CI runs them with Chrome.
- 2027-01-01: new in `emc.rs`: `plane_under_a_thick_board_has_no_return_path_hotspot`, `track_in_short_pieces_has_the_hotspots_of_one_piece`,
  `current_of_a_diagonal_track_is_the_port_current`, `return_vias_are_no_layer_change`,
  `layer_change_needs_a_via_or_plated_pad_of_the_return_net`, `plane_without_a_port_is_a_warning_and_no_hotspot`,
  `size_guard_also_at_zero_frequency`, `board_thickness_zero_is_the_default`; all eight fail on the code before. Unit test
  `chains_join_tracks_end_to_end`. Legend: `t047_viewer_...` (browser, CI only; not run on the code before).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `074e221c` (Linux, local; one batch with 047, 080) | 4809 passed, 5 failed (browser tests of field: no browser here, they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check` | ok |
| CI 53070783168 at `074e221c` | Linux, Windows, cargo deny: success |

## Test changes

TC-047-1 (`hf.rs`), TC-047-2 (`layout_cli.rs`): E0706 text `--freq is an option of the tools hf and
field`. TC-047-3 (`doc.rs`): codes of `src/field` get E0943, E0944. See docs/TEST_CHANGES.md.

## Open points

- INT-08 second part: spectrum of the currents of a transient run (out of scope).
- Return current only in copper that is part of the circuit (049 model: no capacitance, no eddy
  currents); a plane without a port or element carries nothing.
- A gap of the plane exactly at a branch of the track gives no `slot crossing`. A ground via inside the strip under the track lowers the
  return share a little (its land has no segments).

Last complete PROGRESS.md: commit `074e221c`.
