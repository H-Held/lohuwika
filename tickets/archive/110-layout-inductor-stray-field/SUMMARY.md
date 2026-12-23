# 110 - Summary

- Result: `lohuwika layout stray <board>` estimates the voltage that the stray field of inductors induces in sensitive
  tracks, lists the 10 worst, and names bad spots (air gap, toroid return, spiral without a plane). **C1 and C21 are not
  passed.** Docs: [layout.md](../../../docs/api/layout.md#tool-stray-stray-field-of-inductors-lohuwika110).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/110-layout-inductor-stray-field/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Ratios of the notes

| Check | Notes | Allowed | Model | Result |
|---|---|---|---|---|
| C1 drum against toroid, return on top | 80 | 40 to 160 | 27.7 | **not passed** |
| C1 drum against toroid as in the library (return outside) | 80 | 40 to 160 | 5.3 | **not passed** |
| C2 outer against centre gap | 24 | 12 to 48 | 27.3 | passed |
| C3 spiral with plane 1.6 mm below | 93 % | 88 to 98 % | 92.4 % | passed |
| C21 toroid return outside against top | above 10 | above 10 | 5.2 | **not passed** |

- C1 and C21: with the library values the dipole of the drum is only 4 times that of the toroid. The return wire on top
  lies half a body height above the winding, so it cancels only about 80 % at 5 mm. The tests of C1 and C21 check
  the model against a formula by hand, not the target.
- C2 depends on the model of the centre gap. With only the dipole of the part for the centre leg the ratio is about 80
  (not passed). The magnetic circuit adds the part of the ampere turns that drops in the ferrite. It was chosen with the
  target known; the constants are usual values and were not fitted. Ratio 21 to 35 for bodies of 6 to 12 mm and permeability
  1500 to 3000.
- The part of R5 "outside about 2 times the baseline" is not modelled: the baseline is not defined (see `rd.md`).

## Decisions

- 2026-12-23: each `[[inductor]]` names its part file (`part`, relative to the config). The board does not say which library part it is.
- 2026-12-23: `ripple_a` is peak-to-peak, taken as a sine. With `--sim` the steepest slope of `current_signal` counts, as in `loops`.
- 2026-12-23: `stray_dipole` is taken without the field of the air gap and without the return wire of a toroid. The format of LoHuWiKa#109 does not say it.
- 2026-12-23: gap field from the magnetic circuit: the part of the ampere turns that drops in the return path acts outside. Assumed: permeability 2000, centre leg 20 % of the body, factor 2 of the ferrite surface.
- 2026-12-23: PCB spiral from its geometry, not from `stray_dipole`. The library value 3e-3 m² is about half of what its geometry gives (about 6e-3 m²).
- 2026-12-23: a plane shields only when it is solid under the part and along the track (openings up to 3 mm allowed, assumed). A track behind the plane gets 0.
- 2026-12-23: body from the box around the pads, height half of its smaller side, unless the config says it. The height of the gap for `gap_too_close` is 0 by default, the worst case.
- 2026-12-23: copper on the nets of the inductor itself gives no `gap_too_close`: it must reach the part.
- 2026-12-23: `--sim` works for `stray` too. The text of E0706 for other tools still names only `loops`, because an existing test fixes it.
- 2026-12-23: new code E1381 for a part file with errors.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test stray` | 26 passed; 0 failed |
| `cargo test --release -p lohuwika-layout` | all passed but `unknown_tool_is_an_error` (test change needed) and the 4 browser tests of `field` (no browser here) |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs --test docs_commands` | 14 passed, 1 failed (`kelvin_through_the_cli`, test change needed); `test_pairs` 3 passed; `docs_commands` 7 passed |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no browser here, CI runs them) | 3034 passed 0 failed 17 ignored (batch of 065 279 110 287 289) |

## Test changes

TC-110-1 and TC-110-2, in a commit of their own:

- `unknown_tool_is_an_error` (`lohuwika-layout`, `tests/info.rs`) and the last part of `kelvin_through_the_cli`
  (`lohuwika-cli`, `tests/layout_cli.rs`): the tool list of E0706 gets `stray`, like TC-034-1 and TC-034-2.

## Not verified, open points

- The test boards are written in the test as text. They were not opened in KiCad (not available here). No board of a user was checked.
- The model was not compared with a measurement or a field solver.
- Windows was not tested locally.
- C1 and C21 moved to 290 with unchanged limits, with a question to Henry: geometry of the return wire in the part format, other library values, or other targets.
