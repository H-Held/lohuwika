# 086 - Summary

- Result: `lohuwika layout kelvin <board> --dc` gives the sense error of current shunts in percent and of voltage
  taps (`[[sense]]`: feedback, comparator references) in mV, from the DC current distribution. Docs:
  [kelvin.md](../../../docs/layout/kelvin.md#what-a-wrong-tap-costs---dc).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/086-kelvin-error-dc/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | solver unchanged: pads are ideal conductors, a tap anywhere on the shunt pad gives 0 % | a change of the solver is out of scope; the docs say it |
| 2026-12-23 | rows of `--dc` keep `shunt`, `taps`, `pair`; findings of the geometry stay | one answer, nothing lost |
| 2026-12-23 | `kelvin_shared_net`: the voltage of the sense pad counts | no current flows to it; 085 gives no tap point there |
| 2026-12-23 | 4-terminal sense pads without copper to a sink: error 0 | they are connected inside the part |
| 2026-12-23 | order by error divided by its limit | percent and mV are in one list |
| 2026-12-23 | new `Direction::NearZero` for `--compare` | errors have a sign, R6 compares the size |
| 2026-12-23 | `ok` null when the error is not defined and there is no other finding | neither good nor bad |
| 2026-12-23 | `gnd_tap` and `gnd_ref` only together | one alone has no meaning |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test kelvin_dc` (C1 to C3, C5 to C12) | 17 passed; 0 failed |
| C4: tap moved to the pad centre in the code | `rule_pays_off` fails, as wanted |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs --test docs_commands --test cli --test site` | 39 passed; 0 failed |
| clippy, whole workspace | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2485 passed 0 failed 16 ignored (batch of 264 262 263 034 086) |

Example table (test `rule_pays_off`): tap on the track, 2 mm outside of the pad: 6.2664 % with cells of 0.25 mm,
6.3404 % with 0.125 mm, 6.3217 % with 0.025 mm; by hand 6.39 %. Good tap: 0.0000 %.

## Test changes

None.

## Not verified, open points

- The 5 times relation of R3 is a weak proof: the good tap gives exactly 0 % by the model. A tap at the
  outer edge of the pad also gives 0 %; only `kelvin_tap_position` finds it. A finer pad model needs a
  change of the solver and an own ticket.
- The test boards are written by a script and were not opened in KiCad. No board of a user was checked.
- Windows only in CI.
