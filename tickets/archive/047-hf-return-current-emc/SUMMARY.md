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
  largest port current; return path = less than 50 % back within 2 mm; reference layer = nearest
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
- `flock ... cargo test --workspace --release --locked --no-fail-fast` on 6ff00a9a (dev merged): 3809 passed,
  5 failed, 21 ignored. The 5 are the browser tests of `lohuwika-layout --test field` (no headless Chromium
  here, accepted by Dennis); with the Electron stand-in on the same state: `--test field` 22 passed.
  Required tests (all of `lohuwika-layout`) are in that run.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`: clean.
  `cargo deny check`: advisories ok, bans ok, licenses ok, sources ok.
- Windows not tested locally; CI runs Windows.

## Test changes

TC-047-1 (`hf.rs`), TC-047-2 (`layout_cli.rs`): E0706 text `--freq is an option of the tools hf and
field`. TC-047-3 (`doc.rs`): codes of `src/field` get E0943, E0944. See docs/TEST_CHANGES.md.

## Open points

- INT-08 second part: spectrum of the currents of a transient run (out of scope).
- Return current only in copper that is part of the circuit (049 model: no capacitance, no eddy
  currents); a plane without a port or element carries nothing.
- Found on dev, not touched: `crates/lohuwika-cli/a.csv`, `b.csv`, `o.csv` came in with 335.

Last complete PROGRESS.md: commit 6ff00a9a.
