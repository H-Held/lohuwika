# 290: toroid ratios of the stray field check

- Ticket: 290 (split from 110)
- Asked: 2026-12-23, dennisclaude1
- Status: open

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
