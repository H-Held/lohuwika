# 279 - Summary

- Result: the power monitor with SPI reads clocks and CS from `SIN` and B sources right, whatever the largest step.
  A source that is too fast to follow gives a notice. Docs:
  [power-monitor.md](../../../docs/api/power-monitor.md#pulses-inside-of-a-step).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/279-spi-lost-clock-pulses/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | steps end where a source without corners (`SIN`, B source of the time) turns from rising to falling or back | an edge is seen from the two ends of a step; between two turns such a source hides no pulse. The turns of a `SIN` are calculated, so its frequency does not matter |
| 2026-12-23 | only sources that act on CS, or on SCLK of a selected part, count; found once at the start by a walk through the circuit | other circuits, and `PULSE` or `PWL` masters, keep their bits |
| 2026-12-23 | B sources are looked at every 1/8 period of the highest clock (12.5 ns), at uneven distances up to 19 ns; at CS while CS is high every 0.4 us | shorter than the shortest clock phase (50 ns) and a frame (2.4 us). Even distances would take a clock of 80 MHz for a slow one |
| 2026-12-23 | behind other parts there are more points before each turn | a filter or a comparator moves the turn |
| 2026-12-23 | notice `SPI pulses can be missed: a source at <pin> changes faster than 2e+07 Hz`, once per instance | R2; a `SIN` directly at the pin is followed at any frequency and needs none |
| 2026-12-23 | state machines keep the documented limit (R3) | the same points would change the steps, and so the bits, of every circuit with a machine and a `SIN` source; an input names no shortest pulse, so B sources could not be looked at |
| 2026-12-23 | new file `sim/circuit/pulses.rs`; `transient.rs` gets one more step limit | ticket 252 changes `transient.rs` too; `git merge-tree` shows no conflict with its branch |

## Rejected approaches

- Largest step of a quarter of the shortest clock phase while CS is low: safe for every source, but 40 million
  steps for each second with CS low, also with a `PULSE` clock.
- Limit from the frequency of `SIN` sources only: does not help a B source.
- Trial half step: finds only pulses that are longer than half of the step.
- No turn for a way back smaller than the hysteresis: a step can end between the two input levels and hide
  a pulse. Seen in the tests.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core`, fast tests | 509 passed; 0 failed; 2 ignored (#245) |
| `cargo test --release -p lohuwika-cli -p lohuwika-spice -p lohuwika-cosim`, fast tests | 1471 passed; 0 failed; 4 ignored |
| `cargo test --release -p lohuwika-cli --test spi_clock_sources`, all classes (C1, C2) | 6 passed; 0 failed |
| the same without the step limit | 5 failed, as wanted; the test of the notice passes, because the notice is made before the limit |
| 250 random clocks (50 kHz to 10 MHz, largest step 0.03 to 30 periods, `SIN`, B sine, B square, `SIN` with filter and comparator, trapezoid and gear) | `0x2291` 250 times, no notice; without the limit 86 wrong |
| 42 B clocks from 15 MHz to 1 GHz | each run gives a notice (`SPI clock ... above maximum` or `SPI pulses can be missed`) |
| C3: 13 netlists of `examples/`, old and new program | same CSV bytes; golden tests, 099 and 229 pass unchanged |
| clippy, whole workspace; `cargo fmt --all --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 3034 passed 0 failed 17 ignored (batch of 065 279 110 287 289) |

Run time with CS always low, median of 5 (includes reading the CSV):

| Circuit | Before | After |
|---|---|---|
| `PULSE` clock 1 MHz, 10 ms | 9.51 s | 9.39 s, same number of rows |
| `SIN` clock 1 MHz, 10 ms | 0.63 s, wrong bits | 5.36 s |
| B clock 1 MHz, 10 ms | 0.28 s, wrong bits | 5.83 s |
| slow B source at SCLK, 1 s | 0.12 s | 6.97 s |

## Test changes

None, only new tests.

## Not verified, open points

- Pulses that can still be missed without a notice are listed in the docs: a single pulse of a B source below 19 ns
  (0.6 us at CS), clocks without a source of the time (oscillators), parts that multiply the frequency, clocks
  made by a state machine.
- A clock that is not followed can also give `SPI clock <f> Hz above maximum` with a wrong `<f>`.
- A fast `SIN` of small amplitude that acts on CS or SCLK through other parts gives the notice too, also when it is harmless.
- `lohuwika robust` does not print notices (known from 099).
- Medium and slow tests of other files, Windows and macOS were not run by the ticket agent.
