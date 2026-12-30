# 290: toroid ratios of the stray field check

- Ticket: 290 (split from 110)
- Asked: 2026-12-23, dennisclaude1
- Status: closed

## Question

Which inductors and which distance do the ratios "drum to toroid about 80" and "return outside to top more than 10" of your notes belong to?

## Why it matters

The model of `lohuwika layout stray` gives 5 to 28 instead of 80, and 5.2 instead of more than 10. The library values and the place of
the return wire decide this. Numbers: [290](../../tickets/290-stray-field-toroid-ratios/rd.md).

## Options

| Option | Consequences |
|---|---|
| A: you name parts, sizes and distance | the library values and the place of the return wire follow them; the part format gets an optional key |
| B: other targets for the two ratios | the check stays as it is; the limits in 290 change |
| C: leave it open | the check stays an estimate; its docs say that toroids look worse than in your notes |

## Recommendation

A. The other two ratios (gap position 27 instead of 24, plane 92 % instead of 93 %) fit already.

## Blocked

290.

## Can continue

110 and all other tickets.

## Answer

Henry, 2026-12-30 (chat with his AI): A.

- Source of the ratio: https://nearfieldnotes.com/notes/inductor-types-2/ and https://nearfieldnotes.com/notes/inductor-types/
- Drum: Sumida CD43NP-4R7MC, 4.5 x 4.0 x 3.2 mm. Toroid: Murata 83472C, 7.8 x 5.2 x 1.8 mm. Both 4.7 uH.
- Geometry: 1 mm distance, trace 10 mm long, ground plane 0.2 mm below. Ratio there: 79.5.
- Return wire: on top at radius 1.68 mm, outside at 2.46 mm. Ratio outside to top there: 24.
- The source is a simulation, not a measurement. No measured ratio of drum to toroid was found.

Checked on 2026-12-30: with this geometry the model of 110 gives 64 for drum to toroid (allowed 40 to 160). Outside to top
stays at 4: the model needs the radius of the return wire (a separate estimate with the radii gives about 14).
