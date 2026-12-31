# Timing tolerance of communication links

Sender and receiver never run at exactly the same rate. LoHuWiKa knows how much each protocol
allows, checks it and reports every violation. You may change a limit, never silently.
Ticket: LoHuWiKa#041.

Example: an ATmega328P at 16 MHz with `UBRR` = 103 sends 16 MHz / (16 · 104) = 9615.4 baud. That is
0.16 % too fast for 9600 baud and fine for UART.

```text
$ lohuwika comm check --protocol uart --mode 8N1 --tx-baud 9615 --rx-baud 9600
uart 8N1: mismatch 0.1563 %, limit 4.0 %: ok
source: Microchip ATmega8A data sheet, section 24.8.3, table 24-2 (16 samples per bit), 8 bits
```

## How it is computed

- Unit `%`: mismatch = `|f_tx − f_rx| / f_rx`. It compares **both sides**. Data sheets often give a value
  for one side: ±2.0 % per side is 4.0 % here.
- Unit `Hz`: the sender also sends its clock, so there is no mismatch. Its rate must not be above
  the limit. `--rx-baud` is not needed; for `spi` it is the highest clock of the receiving part.
- A value equal to the limit is inside.

## Command `lohuwika comm check`

| Option | Meaning |
|---|---|
| `--protocol <p>`, `--mode <m>` | row of the table below; upper and lower case are the same |
| `--tx-baud <f>`, `--rx-baud <f>` | rates in baud or Hz, also `115.2k`, `1meg` |
| `--config <file>` | project file with `[[comm_tolerance]]` |
| `--json` | one JSON line instead of text |

JSON keys: `protocol`, `mode`, `tx`, `rx`, `unit`, `measured`, `limit`, `result` (`ok`, `violation`,
`not checked`), `source`, `verified`, `override` (null, or `protocol`, `mode`, `unit`, `old`, `new`, `reason`).
`measured` and `limit` are null when not checked. `source` and `verified` belong to the limit in use: with
an own limit `source` is `project file (reason: <reason>)` and `verified` is `false` (LoHuWiKa#276).

| Exit code | When |
|---|---|
| 0 | inside the limit, or no limit known |
| 1 | error in the project file, unknown protocol or mode |
| 2 | invalid command line |
| 3 | violation |

## Table

File: [library/comm/tolerances.toml](../../library/comm/tolerances.toml), part of the program. Check it
with `lohuwika-libcheck check library/comm/tolerances.toml`. Every row needs a `source` or
`status = "missing"`. All sources were read on 2026-12-22. `verified = false` marks a value that nobody
compared with its source; the output says so.

| Protocol | Mode | Limit | Physical limit | Same limit | Source |
|---|---|---|---|---|---|
| uart | `5N1` | 6.0 % | 6.67 % | `5N2` | Microchip ATmega8A data sheet, section 24.8.3, table 24-2 (16 samples per bit), 5 bits |
| uart | `6N1` | 5.0 % | 5.79 % | `6N2`, `5E1`, `5O1`, `5E2`, `5O2` | Microchip ATmega8A data sheet, section 24.8.3, table 24-2 (16 samples per bit), 6 bits |
| uart | `7N1` | 4.0 % | 5.11 % | `7N2`, `6E1`, `6O1`, `6E2`, `6O2` | Microchip ATmega8A data sheet, section 24.8.3, table 24-2 (16 samples per bit), 7 bits |
| uart | `8N1` | 4.0 % | 4.54 % | `8N2`, `7E1`, `7O1`, `7E2`, `7O2` | Microchip ATmega8A data sheet, section 24.8.3, table 24-2 (16 samples per bit), 8 bits |
| uart | `9N1` | 3.0 % | 4.14 % | `9N2`, `8E1`, `8O1`, `8E2`, `8O2` | Microchip ATmega8A data sheet, section 24.8.3, table 24-2 (16 samples per bit), 9 bits |
| uart | `9E1` | 3.0 % | 3.78 % | `9O1`, `9E2`, `9O2` | Microchip ATmega8A data sheet, section 24.8.3, table 24-2 (16 samples per bit), 10 bits |
| uart | `5N1-x8` | 5.0 % | 5.66 % | `5N2-x8` | Microchip ATmega8A data sheet, section 24.8.3, table 24-3 (8 samples per bit), 5 bits |
| uart | `6N1-x8` | 4.0 % | 4.92 % | `6N2-x8`, `5E1-x8`, `5O1-x8`, `5E2-x8`, `5O2-x8` | Microchip ATmega8A data sheet, section 24.8.3, table 24-3 (8 samples per bit), 6 bits |
| uart | `7N1-x8` | 3.0 % | 4.35 % | `7N2-x8`, `6E1-x8`, `6O1-x8`, `6E2-x8`, `6O2-x8` | Microchip ATmega8A data sheet, section 24.8.3, table 24-3 (8 samples per bit), 7 bits |
| uart | `8N1-x8` | 3.0 % | 3.9 % | `8N2-x8`, `7E1-x8`, `7O1-x8`, `7E2-x8`, `7O2-x8` | Microchip ATmega8A data sheet, section 24.8.3, table 24-3 (8 samples per bit), 8 bits |
| uart | `9N1-x8` | 3.0 % | 3.53 % | `9N2-x8`, `8E1-x8`, `8O1-x8`, `8E2-x8`, `8O2-x8` | Microchip ATmega8A data sheet, section 24.8.3, table 24-3 (8 samples per bit), 9 bits |
| uart | `9E1-x8` | 2.0 % | 3.23 % | `9O1-x8`, `9E2-x8`, `9O2-x8` | Microchip ATmega8A data sheet, section 24.8.3, table 24-3 (8 samples per bit), 10 bits |
| i2c | `standard` | 100 kHz | - | - | NXP UM10204 Rev. 7.0, table 11, SCL clock frequency |
| i2c | `fast` | 400 kHz | - | - | NXP UM10204 Rev. 7.0, table 11, SCL clock frequency |
| i2c | `fast-plus` | 1000 kHz | - | - | NXP UM10204 Rev. 7.0, table 11, SCL clock frequency |
| spi | `any` | receiving part | - | - | data sheet of the receiving part, highest clock |
| usb | `low-speed` | 1.5 % | - | - | Universal Serial Bus Specification Revision 2.0, section 7.1.11, low-speed functions |
| usb | `full-speed` | 0.25 % | - | - | Universal Serial Bus Specification Revision 2.0, section 7.1.11, full-speed only functions |
| usb | `high-speed` | 0.05 % | - | - | Universal Serial Bus Specification Revision 2.0, section 7.1.11, high-speed |
| can | `125k` | 3.16 % | 3.16 % | `100k`, `83k3`, `50k`, `33k3`, `20k`, `10k` | STMicroelectronics AN2352 Rev 2, section 1.4, largest system clock tolerance |
| can | `250k` | none | - | `500k`, `800k`, `1M`, `fd` | - |
| lin | `synced` | 2.0 % | - | - | LIN Specification Package Revision 2.2A, section 6.3, table 6.2, parameter 4 |
| lin | `slave-slave` | 2.0 % | - | - | LIN Specification Package Revision 2.2A, section 6.3, table 6.3, parameter 5 |
| lin | `unsynced` | 14.0 % | - | - | LIN Specification Package Revision 2.2A, section 6.3, table 6.1, parameter 3 |

- **uart:** data bits, parity (`N`, `E`, `O`), stop bits. `-x8`: the receiver takes 8 samples per bit
  instead of 16. The value is for receivers that sample like AVR parts; others may differ.
- **usb:** the source limits the sender against the nominal rate. Give 1.5, 12 or 480 Mb/s as `--rx-baud`.
- **can:** 3.16 % needs the best possible bit timing and works up to 125 kbit/s. Above that the bit timing of
  your bus decides. Give your own value.
- **lin:** `synced`: slave after the sync field against the master. `slave-slave`: between two slaves.
  `unsynced`: slave before the sync field against the nominal rate.

## Own limits

In the project file `<netlist stem>.lohuwika.toml`:

```toml
[[comm_tolerance]]
protocol = "uart"
mode = "8N1"
limit = 4.4                      # in the unit of the row
reason = "receiver with 32 samples per bit"   # required
```

- It changes this mode only, not the ones with the same limit.
- `lohuwika run`, `lohuwika test` and `comm check --config` print on standard error
  `notice: tolerance for <protocol> <mode> changed by user: <old> -> <new> (reason: <reason>)`.
- The report files name it too: `comm_overrides` in the JSON of [run](report.md#json) and
  [test](test.md#test-report-12---json), a property in JUnit, the messages of the HTML page, a line in the
  text of `lohuwika test`.
- Above the physical limit it is allowed, with
  `warning: <protocol> <mode> limit <new> is above the physical limit <hard>; frames will fail`.

## Violations during a run

An engine user reports a link with `Transient::check_link(link, limit, f_tx, f_rx)` (Rust, crate
`lohuwika-core`, module `comm`). A violation is kept with time, link, measured value and limit in
`SimResult::link_violations`. The simulation goes on. At the end:

```text
communication tolerance violations: 1
time     | link | protocol | mode | measured | limit
0.0005 s | log  | uart     | 8N1  | 4.1667 % | 4.0 %
```

- `lohuwika run --strict`: a violation ends with exit code 3 and `error E0800: <n> communication tolerance violations`.
  Not with `--mc`, `--wc` and `.step`.
- `lohuwika test`: a violation gives the test the status `error` with E0800.
- **Not yet:** no command reports links by itself. The coupling with firmware emulators (SIL-01) will do it.

## Errors

| Code | Text | Exit |
|---|---|---|
| E0800 | `error E0800: <n> communication tolerance violations` | 3; `lohuwika test`: 1 |
| E0801 | `error E0801: tolerance override for <protocol> <mode> needs a reason` | 1 |
| E0802 | `error E0802: unknown protocol '<p>' or mode '<m>'; known: <list>` | 1 |
| E0803 | `E0803: <protocol> <mode>: rate must be a number above 0, got <rate>` (engine API) | - |
| E1303, E1304 | project file not readable, or wrong, as [lohuwika test](test.md#errors) | 1 |

Limit not known: `notice: no tolerance known for <p> <m>; not checked`, exit 0.
