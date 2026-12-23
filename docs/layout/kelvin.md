# Kelvin connection of a current shunt

How to connect the sense tracks of a shunt, why it matters, and how to fix what
`lohuwika layout kelvin` finds. Command, config and JSON: [layout.md](../api/layout.md#tool-kelvin-sense-connection-of-shunts-lohuwika085).

## The rule

The two sense tracks start **at the middle of the inner edges** of the shunt pads, **symmetric**, and
then run **close and parallel** to the measuring part. Never tap further out on the pad or on the
current track.

```text
         current ->                                current ->
 =========+--------+                      +--------+=========
          | pad 1  |-- sense +  sense - --| pad 2  |
 =========+--------+         |  |         +--------+=========
                             |  |
                             |  |   close and parallel
                           +------+
                           | INA  |
                           +------+
```

A 4-terminal shunt has its own sense pads. This is the best choice: the tap is inside the part.

Source: Henry, 2026-12-09, from the video "Kelvin connection" (youtube.com/watch?v=RnZk9kaUJ9w). In
the video a tap 2 mm beside the right place gives an error of +41 %.

## Why the error grows

- A shunt has a few milliohm. Copper between the tap and the resistor adds to it: a square of 35 um
  copper has about 0.5 mOhm.
- The current leaves the pad mostly at the inner edge and flows there from all sides (current
  crowding). Voltage differs from place to place on the pad. Only the middle of the inner edge is
  close to the voltage of the resistor.
- Taps in different places on the two pads add different errors, which do not cancel.
- Copper gets hotter with the current and its resistance rises by about 0.4 % per K. The error is not
  constant and cannot be calibrated away.
- Two tracks far apart enclose an area. A changing magnetic field, for example of a switching
  converter, induces a voltage there.

## How to give the tap a place: net tie

Without a net tie the sense signal and the current are one net in KiCad. The router may then connect
the sense track anywhere. A net tie (footprint `NetTie-2_...`) gives the sense track its own net and
fixes the place of the tap. Put its first pad on the middle of the inner edge of the shunt pad.

## Findings and what to do

| Finding | Meaning | Fix |
|---|---|---|
| `kelvin_tap_position` | the tap is beside the middle (`center_tol`) or more than 0.5 mm inside the pad | move the net tie or the end of the track to the middle of the inner edge |
| `kelvin_asymmetric` | the two taps are in different places along their edges | move one tap so that both mirror each other |
| `kelvin_pair_gap` | the tracks are far apart on average (`max_gap_mm`) | route both tracks side by side, from the shunt on |
| `kelvin_pair_length` | one track is longer (`max_length_diff_mm`) | take the same way for both |
| `kelvin_pair_area` | the tracks enclose a large area (`max_pair_area_mm2`) | as for the gap; move the measuring part closer |
| `kelvin_shared_net` | the sense pad is connected to the current track, not to the shunt pad | net tie at the shunt pad, or a 4-terminal shunt |
| `kelvin_no_tap` | nothing leads from this shunt pad to the sense pads | route the track; check `sense` and `meas` in the config |

Errors: E0740, the part has not 2 or 4 pads. E0741, `sense` or `meas` does not have exactly 2 pads.

## What a wrong tap costs: `--dc`

`lohuwika layout kelvin <board> --dc` solves the current distribution in the copper and gives the error in
percent. It needs the current and the resistance of the shunt in the config. The name of the element is
free, but every name in the config is used only once.

```toml
[dc]
grid_mm = 0.25

[[dc_source]]
name = "in"
pad = "J1.1"
current = 10.0

[[dc_sink]]
name = "out"
pad = "J2.1"

[[dc_element]]
name = "R1"
pads = ["R1.1", "R1.2"]
resistance = 0.005

[[kelvin]]
name = "k1"
shunt = "R1"
meas = ["U1.1", "U1.2"]
max_error_pct = 1.0             # default 1.0
```

Example with this config: shunt 5 mOhm in 2512, 10 A, current track 3 mm wide, 35 um copper. The boards
are synthetic, in `crates/lohuwika-layout/tests/fixtures/`. The test `rule_pays_off` compares the table with
a run.

| Board | Tap 2 | Error, cells of 0.25 mm | Error, cells of 0.125 mm |
|---|---|---|---|
| `kelvin_good.kicad_pcb` | middle of the inner edge | 0.0000 % | 0.0000 % |
| `kelvin_track.kicad_pcb` | on the current track, 2 mm outside of the pad | 6.2664 % | 6.3404 % |

- **Cell size:** half the cell size changes the error on the track by 0.07 percentage points. Cells of
  0.025 mm give 6.3217 %. By hand, 2 mm of the track give 6.39 %.
- **The 0 % is a property of the model.** The tool `dc` takes a pad as an ideal conductor. Every tap on
  the shunt pad then has the voltage of the pad, also one at the outer edge. The error inside the pad
  is not calculated. Only the check of the position (`kelvin_tap_position`) finds such a tap.
- A sense pad on the current net (`kelvin_shared_net`) counts with its own voltage. That is the voltage of
  the place where its track leaves the current track. It belongs to the shunt pad on its net, wherever the
  measuring part is and however it is turned.
- The sense pads of a 4-terminal shunt are taken as connected to the resistor inside the part: error 0.

## Voltage taps: `[[sense]]`

Every measured voltage has the same problem: the current makes a voltage drop between the tap and the
place that is meant. `[[sense]]` names both pads. `--dc` calculates
`(V(tap) - V(ref)) - (V(gnd_tap) - V(gnd_ref))` in mV.

**Feedback of a converter:** the divider shall see the voltage at the output capacitor, against the
ground pin of the controller. Tap the output track at the capacitor, not at the inductor.

```toml
[[sense]]
name = "feedback"
tap = "R71.2"                   # top of the divider
ref = "C3.1"                    # output capacitor
gnd_tap = "R72.2"               # bottom of the divider
gnd_ref = "U3.4"                # ground pin of the controller
max_error_mv = 5.0              # default 5.0
```

**Reference of a comparator:** the threshold divider shall have the same ground as the shunt. If
its ground is somewhere else in the plane, the return current shifts the threshold.

```toml
[[sense]]
name = "over-current"
tap = "R81.2"                   # ground of the threshold divider
ref = "R1.2"                    # ground side of the shunt
```

| Finding | Meaning | Fix |
|---|---|---|
| `kelvin_error` | the sense error of the shunt is above `max_error_pct` | tap at the middle of the inner edge, with a net tie |
| `sense_error` | the voltage drop between tap and reference is above `max_error_mv` | move the tap to the reference, or keep the load current away from the copper between them |

Errors: E0742, the config has no `[[dc_source]]` or no `[[dc_sink]]`. E0743, no `[[dc_element]]` lies
between two pads of the shunt.

## Limits of the check

- Without `--dc` it checks geometry, not the error in percent.
- `--dc` is for direct current and ideal pads. It knows no thermal voltage, no temperature coefficient of the
  shunt and no induced voltage.
- A pad counts as its box (`size`), also when it is round or has another shape.
- The way of the sense signal follows tracks, vias and pads. Zones are not a way: a sense track that
  meets a zone of the current net counts as shared.
- The tap is the end of the sense track on the pad. If another track branches off there, the tap is at the branch.
- A sense track that goes on as the track of the load: the tap is where the width changes on the pad. If both have
  the same width, nothing tells them apart: it counts as one track through the pad, and the tap is its place next to
  the centre. A straight track gives the same tap and the same length in one or several pieces, also when the
  sense track turns back on the shunt pad. Pieces of one width that differ from a straight line by less than
  2 nm are one track.
- A wider piece at the end of the sense track that stays on the pad belongs to the sense track. If a zone
  carries the load from there, the tap is found too deep.
- A filter between the shunt and the measuring part splits the sense net. Give the pads of the filter
  as `meas`.
