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

## Limits of the check

- It checks geometry, not the error in percent.
- A pad counts as its box (`size`), also when it is round or has another shape.
- The way of the sense signal follows tracks, vias and pads. Zones are not a way: a sense track that
  meets a zone of the current net counts as shared.
- The tap is the end of the sense track on the pad. If another track branches off there, the tap is at the branch.
- A filter between the shunt and the measuring part splits the sense net. Give the pads of the filter
  as `meas`.
