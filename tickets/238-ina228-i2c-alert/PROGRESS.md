# 238 - Progress

Updated: 2026-12-23 07:30 UTC

## State

Done.

## Next step

The coordinator reviews and merges.

## Decisions and assumptions

- 2026-12-23: slave as a small decoder in the core (`power_monitor/i2c.rs`), pins in `sim/circuit/monitor/i2c.rs`. Why: same shape as 099. Shared with SPI: input levels, edge search, protection against lost pulses, latched read and clearing of flags, ALERT.
- 2026-12-23: new optional table `[registers.i2c]` with all limits of the bus timing. `spi` and `i2c` together are E0004. Why: thresholds and times are part data (R5).
- 2026-12-23: the part has 400 kHz as in the data sheet. The parameter `fast_plus=1` takes the times of UM10204 for 1 MHz. Why: R5 asks for fast-mode plus, the data sheet SLYS021A does not have it.
- 2026-12-23: a violated time drops the transfer up to the next START, without ACK. The pointer and a write count at the 9th rising edge. Why: so a hold time violated after the last bit still leaves the pointer unchanged (C13).
- 2026-12-23: notice once per instance and limit. Why: a master with a wrong time breaks it in every transfer.
- 2026-12-23: SDA of the part changes 100 ns after SCL fell (assumed). Why: a change at once would break the hold time of a second monitor on the bus.
- 2026-12-23: A0 and A1 are read from their voltages: once while SCL is high and SDA is low, once the other way round. Why: this tells GND, VS, SDA and SCL apart without a look at the netlist.
- 2026-12-23: the 10 mA of SDA and ALERT are `[[limits]]` with `min_time` 1 us, not `abs_max_current`. Why: the peak that empties the capacitance of the bus (66 mA for some ns with 100 pF) ended every run with E1470.
- 2026-12-23: the notice names the instance as the other messages: `xu1`, not `U1` (as 099).

## Rejected approaches

- Changing SDA at the same time as SCL and leaving out the own edges in the check of the hold time: fails with two monitors on one bus.
- A key `adcrange` in `[registers]` for C2: ADCRANGE is a bit of CONFIG that the master writes, and an existing test expects E0004 for this key.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test power_monitor_i2c` (C6, C11 to C17) | 17 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck --test registers` (C2, errors of the new table) | 8 passed; 0 failed |
| `lohuwika-libcheck check --deny-warnings library` (C1) | 45 files: 0 errors, 0 warnings |
| `lohuwika library-test library` (C1) | 67 passed, 0 failed |
| core, spice, cosim, libformat, libcheck, cli, without medium and slow | 2390 passed; 0 failed; 8 ignored |
| `--test spi_clock_sources`, all classes (279 still holds) | 6 passed; 0 failed |
| 200 random masters (10 to 400 kHz, largest step 0.03 to 30 periods, all address pins, edges 1 to 20 ns, with and without 50 pF) | 200 right, no notice |
| clippy, whole workspace; `cargo fmt --all` | clean |

## Test changes

None, only new tests.

## Open problems

- C2: libcheck refuses `adcrange = 7` with E0004 (unknown key) and names it. It is not an error about the value 7: the part data has no such field.
- Not modelled, but in the data sheet: SMBus alert response address, high-speed mode, spike filters, 100 ns more hold time when an address pin is at SDA.
- Not compared with a real chip. No run with firmware as master (`--cosim`).
- The part of 099 keeps `abs_max_current` for SDO and ALERT: 100 pF at SDO ends a run with E1470 (0.11 A for some ns). Not changed here, worth a ticket.
- No test compares `i2c_master.inc` with the output of `i2c_master.py`.
