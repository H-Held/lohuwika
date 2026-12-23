# 238 - Summary

- Result: `generic_power_monitor_20bit_i2c` (compatible with INA228) is read and written by any I²C master:
  the part decodes transfers from the voltages at SDA and SCL, takes one of 16 addresses from A0 and A1,
  ignores transfers that break the bus timing (with a notice), and ALERT works. Example
  `examples/ina228-shunt/`. Docs: [power-monitor.md](../../../docs/api/power-monitor.md#i2c).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/238-ina228-i2c-alert/PROGRESS.md` on the ticket branch, the commit
  before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | slave as a small decoder in the core; input levels, edge search, protection against lost pulses, latched read and ALERT are shared with SPI | same shape as 099 |
| 2026-12-23 | new optional table `[registers.i2c]` with all limits of the bus timing; together with `spi` it is E0004 | thresholds and times are part data |
| 2026-12-23 | 400 kHz as in the data sheet; parameter `fast_plus=1` takes the times of UM10204 for 1 MHz | R5 asks for fast-mode plus, SLYS021A does not have it |
| 2026-12-23 | a violated time drops the transfer up to the next START; pointer and writes count at the 9th rising edge (assumed) | a hold time violated after the last bit still leaves the pointer unchanged |
| 2026-12-23 | notice once per instance and limit, with the name `xu1` | a wrong master breaks the same time in every transfer; names as in 099 |
| 2026-12-23 | SDA of the part changes 100 ns after SCL fell (assumed) | else it breaks the hold time of a second monitor on the bus |
| 2026-12-23 | A0 and A1 are decoded from their voltages | GND, VS, SDA and SCL differ in two points of the first clock |
| 2026-12-23 | 10 mA limit of SDA and ALERT as `[[limits]]` with `min_time` 1 us | the peak that empties the bus capacitance ended every run with E1470 |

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
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 3143 passed 0 failed 17 ignored (batch of 238 293 294 295 297) |

## Test changes

None.

## Not verified, open points

- C2: libcheck refuses `adcrange = 7` with E0004 (unknown key) and names the key. It does not check the value 7:
  ADCRANGE is a bit of the register CONFIG, the part data has no such field, and an existing test of 098
  expects E0004.
- In the data sheet but not modelled: SMBus alert response address, high-speed mode, spike filters, the 100 ns
  more hold time when an address pin is at SDA.
- Not compared with a real chip. No run with firmware as I²C master (`--cosim`).
- Found in the part of 099, not changed: 100 pF at SDO ends a run with E1470 (`sdo.abs_max_current`, 0.11 A for
  some ns). Its pins need `min_time` too; worth a ticket.
- No test compares `i2c_master.inc` with the output of `i2c_master.py`.
