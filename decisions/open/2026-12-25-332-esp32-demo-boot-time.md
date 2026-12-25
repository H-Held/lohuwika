# 332: move the times of the ESP32-S3 demo example by 10 ms?

- Ticket: 332
- Asked: 2026-12-25, dennisclaude1
- Status: open

## Question

May 332 move the button step of `examples/esp32-demo` from 48 ms to 58 ms,
the run end from 70 ms to 80 ms, and the `time` fields of `expected.json` by
10 ms? The real firmware now starts at 53 ms instead of 43 ms, because the
emulator got closer to the chip (emu#053 CPU clock, emu#052 UART wire time).

## Why it matters

The CI job "Emulators" of lohuwika-emu runs this example with the real
firmware. It is red on emu `dev` since 2026-12-25: `GPIO2: 17 edges, expected
20 or more`, `GPIO43: no line 'tick 2'`. Measured cause and values:
[332](../../tickets/332-esp32-demo-boot-time/rd.md).

## Options

| Option | Consequences |
|---|---|
| A: step 58 ms, run 80 ms, `time` fields +10 ms, fake script and README alike | emu CI green. Measured values, `.check` limits and test limits stay; tried locally, all three firmware tests pass with the same values. Run 10 ms longer |
| B: no change, emu reverts emu#052 and emu#053 | emu CI green. The emulator is wrong again (cycle waits 6 times too long, UART without wire time); your answer A for their golden times is undone |
| C: no change | emu `dev` stays red |

## Recommendation

A. Only the stimulus time and the run length follow the new boot time; no
value or limit is loosened.

## Blocked

332, and with it a green emu `dev`.

## Can continue

Everything else.

## Answer

Only Henry's explicit answer, with date. Filled in by Henry's AI.
