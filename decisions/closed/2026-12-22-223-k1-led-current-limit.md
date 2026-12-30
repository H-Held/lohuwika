# 223: limit for the LED current of K1

- Ticket: 223
- Asked: 2026-12-22, dennisclaude1
- Status: closed

## Question

May the LED current of K1 differ from ngspice by up to 2 % instead of 1 %, until ticket 221 (power MOSFET model) is done?

## Why it matters

The run works now, but this one value misses the limit of R3: 1.1050 A, ngspice 1.120 A, 1.3 %. Numbers:
[223](../../tickets/223-newton-fail-inductive-commutation/rd.md), branch `ticket/223-newton-commutation`, `PROGRESS.md`.

## Options

| Option | Consequences |
|---|---|
| A: 2 % for this value, 1 % again with 221 | 223 merges now |
| B: 1 % stays | 223 waits for 221, which itself needs 223; `dev` keeps stopping on such circuits |
| C: do not compare this value | 223 merges, no test sees a wrong current |

## Recommendation

A. The solver is not the cause: step, tolerance, method and start all give 1.10498 A.

## Blocked

Merge of 223 (check C4). 221 needs it.

## Can continue

All other tickets.

## Answer

Henry, 2026-12-30 (chat with his AI): A. 2 % for this value until the K1 netlist uses the model of 221, then 1 % again.

Checked on 2026-12-30: ngspice 46 with the same level 1 model also gives 1.10498 A, so the solver is not the cause. With a
nonlinear gate-drain capacitance (VDMOS) ngspice gives 1.110 A, 0.9 % from 1.120 A: 1 % is tight. The source of the rest is open. The
fix of 223 is on `dev` already (with 160); open are only the limit and check C4.
