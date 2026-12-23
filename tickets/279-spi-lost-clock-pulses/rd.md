# 279 - Power monitor with SPI: clock pulses inside of one step are lost

- Status: in-progress
- Difficulty: hard (events inside of a step, step control)
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/279-spi-lost-clock-pulses
- Merge into: dev
- Needs: none
- Related: 099, 229, 278
- Decision: none
- Version impact: Z

## Goal

The SPI slave looks for an edge only between the two ends of a step. A clock without breakpoints (`SIN`, B source)
can go through a full low or high phase inside of one step. The slave misses bits and answers a wrong value:
exit code 0, no notice. `docs/api/power-monitor.md` promises a point at every edge.

```spice
sine clock
V1 bus 0 12
VS vs 0 3.3
Rshunt bus load 0.5m
I1 load 0 10
XU1 bus load bus vs 0 cs sclk sdi sdo alert generic_power_monitor_20bit_spi
R1 vs sdo 100k
R2 sdo 0 100k
R3 vs alert 10k
Vcs cs 0 PWL(0 3.3 0.9u 3.3 0.91u 0)
Vk sclk 0 SIN(1.65 1.65 1meg 1u 0 -90)
B2 sdi 0 V=(time<7.01u||(time>8.01u&&time<9.01u))?3.3:0
.tran 1u 26u
.end
```

SDO at 1.70 us + k * 1 us, k = 0 to 23: `0x3fff` with `.tran 1u 26u`, `0x0` with `.tran 1u 26u 0 300n`, right
(`0x2291`) with `.tran 10n 26u`. A `PULSE` clock is right with all three.

## Requirements

- R1: The netlist above reads `0x2291` with all three `.tran` lines, also with the clock as B source.
- R2: Where a pulse can still be missed, the run says so with a notice, and the docs name the limit.
- R3: Inputs of state machines (229) have the same limit. Use the same way for them if it needs no change of results; else keep the documented limit and record why.
- R4: Circuits without such a part keep their bits.

## Edge cases and errors

- A clock faster than 10 MHz keeps its notice.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/monitor.rs`, `machine.rs`, step control in `transient.rs`; `docs/api/power-monitor.md`, `docs/api/library.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 278; a cleanup does not fix bugs.
