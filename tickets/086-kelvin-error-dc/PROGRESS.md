# 086 - Progress

Updated: 2026-12-23 03:00 UTC

## State

R1 to R6 are implemented with tests and docs. Not committed by the agent.

## Next step

Review, full test run, merge.

## Decisions and assumptions

- 2026-12-23: the solver is unchanged. It takes pads as ideal conductors, so every tap on the shunt pad
  gives 0 %, also at the outer edge (`kelvin_outer`). Documented in `docs/layout/kelvin.md`. The finding
  `kelvin_tap_position` stays the only check for this.
- 2026-12-23: `results` of `--dc` keep `shunt`, `taps` and `pair`; the findings of the geometry stay. The
  ticket only lists the new keys.
- 2026-12-23: `kelvin_shared_net` has no tap point in 085. `--dc` uses the voltage of the sense pad: no
  current flows to it, so it has the voltage of its branch. Needed for `kelvin_track`.
- 2026-12-23: 4-terminal sense pads without copper to a sink: error 0, because they are connected inside the part.
- 2026-12-23: `ok` is null when the error is not defined and there is no other finding.
- 2026-12-23: order by error divided by its limit, because percent and mV are in one list.
- 2026-12-23: new `Direction::NearZero`, because errors have a sign and R6 compares the size.
- 2026-12-23: `gnd_tap` and `gnd_ref` only together (E0705). A tap without a voltage gives null and a warning.
- 2026-12-23: a missing source or a missing sink alone is also E0742.
- 2026-12-23: the config of 085 stays without a hint that `[[sense]]` needs `--dc`; the docs say it.

## Ideas

- A finer model of the pad (contact at the inner edge) would show the error of a tap at the outer edge. It
  needs a change of the solver: out of scope here, own ticket.

## Rejected approaches

- Separate baseline file for `--dc`: the ticket does not ask for it.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test kelvin_dc` | 17 passed; 0 failed |
| `cargo test --release -p lohuwika-layout` | all passed except 4 tests in `tests/field.rs` that need a browser |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs --test docs_commands --test cli --test site` | 39 passed; 0 failed |
| C4: sense pad replaced by the pad centre in the code | `rule_pays_off` fails, as wanted; code restored |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |

## Test changes

None.

## Open problems

- The round ends of the load tracks of the 085 boards touch the net ties. `dc` warns about cells of two nets.
  No load current flows there.
- Not run on Windows. The boards were not opened in KiCad.
