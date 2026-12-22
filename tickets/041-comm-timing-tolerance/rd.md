# 041 - Timing tolerance per communication protocol (UART, I2C, SPI, CAN, LIN, USB)

- Status: in-progress
- Difficulty: hard (sourced default table, user override with notice, report path used by later co-simulation)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/041-comm-timing-tolerance
- Merge into: dev
- Needs: none
- Related: SIL-01 (emulator coupling uses it), emu#005 (AVR UART reports real 9615 baud for nominal 9600)
- Decision: none
- Version impact: Y

## Goal

Sender and receiver never run at exactly the same rate. Example: ATmega328P
at 16 MHz with `UBRR` = 103 sends 16 MHz / (16 · 104) = 9615.4 baud, +0.16 %
against 9600. Fine for UART, which tolerates about ±2 % per side. LoHuWiKa must know such
limits per protocol, check them in simulations and tests, and report every
violation. The user may change a limit, but never silently.

## Requirements

- R1: Default table `library/comm/tolerances.toml`: per protocol and mode
  the allowed value, unit, and `source` (standard or document name, section).
  Start set:
  - UART async, 8 data bits, no parity, 1 stop bit, 16× oversampling: total
    rate mismatch ±4.0 % = ±2.0 % for each side (recommended max error per
    side, AVR datasheet USART chapter; verify and name exact table)
    (assumed: the check compares both sides, R6 formula).
  - UART other frame lengths: own row each, from the same source.
  - I2C: max SCL frequency 100 kHz (standard), 400 kHz (fast), 1 MHz (fast
    plus); clock is sent, so no rate mismatch check.
  - SPI: max clock of the receiving part (part parameter); no mismatch check.
  - USB full speed: ±0.25 % (verify source). CAN, LIN: values to research
    in this ticket with source; if no source found: row `status = "missing"`
    and no check (stated in output).
  Values without verified source get `verified = false` and the output says
  so.
- R2: Check API and command `lohuwika comm check --protocol uart --mode 8N1 --tx-baud 9615 --rx-baud 9600 [--config <file>]`.
  Output: mismatch (%), limit (%), `ok` or `violation`, source of the limit.
  `--json` for AI.
- R3: User override in project config `[[comm_tolerance]]`: `protocol`,
  `mode`, `limit`, `reason` (text, required). On every run that uses it:
  stderr line and report line
  `notice: tolerance for <protocol> <mode> changed by user: <old> -> <new> (reason: <reason>)`.
- R4: Violations during a simulation (API for engine and later emulator
  coupling SIL-01): event in log with time, link name, measured mismatch,
  limit. Simulation continues. At the end summary
  `communication tolerance violations: <n>` plus table. With `--strict`
  and in test runs: exit code not 0 (`error E0800: <n> communication tolerance violations`).
- R5: Tests may use an override only with reason; test report lists all
  overrides.
- R6: Docs `docs/api/comm-tolerance.md`: how mismatch is computed
  (`|f_tx − f_rx| / f_rx`), table, override rules.

## Edge cases and errors

- Override without `reason`: `error E0801: tolerance override for <protocol> <mode> needs a reason`, exit 1.
- Override wider than the hard physical limit of the protocol, if the table has one (example UART 8N1: about ±4.5 %, verify): allowed, but extra line `warning: <protocol> <mode> limit <new> is above the physical limit <hard>; frames will fail`.
- Unknown protocol or mode: `error E0802: unknown protocol '<p>' or mode '<m>'; known: <list>`, exit 1.
- Row with `status = "missing"`: no check, line `notice: no tolerance known for <p> <m>; not checked`.

## Affected areas

- `library/comm/` (new), `crates/lohuwika-libformat/` (table format), `crates/lohuwika-core/` (check API, run summary), `crates/lohuwika-cli/` (`comm check`, `--strict`, override list in the `lohuwika test` report, `test_cmd.rs`), `docs/api/comm-tolerance.md`, `CHANGELOG.md`.

## Out of scope

- The emulator coupling itself (SIL-01). Bit-level UART sampling simulation.
- Changing emu: emu keeps reporting the real rate.

## Decisions and assumptions

- 2026-12-08: Henry: default limit per protocol, user may change it but only with notice; used in tests; violations logged and listed at the end.
- 2026-12-08: error range E0800 to E0809.
- (assumed) Simulation continues after a violation, so the user sees the effect. Strict mode for tests.
- 2026-12-21: ±2.0 % is the recommendation for one side, not for the sum (specialist knowledge, datasheet not opened). Check compares both sides, so limit 2 × 2.0 = 4.0 %, below the physical ≈ ±4.5 %. Example: 117647 against 115200 = +2.12 % works on real hardware and was a `violation` before.
- 2026-12-21: 4.0 % checked against Microchip data sheets: 8N1 normal speed total error +4.58/-4.54 %, recommended ±2.0 % per side when both sides share it. Double speed (8×): ±1.5 % per side, so an own row with 3.0 %.
