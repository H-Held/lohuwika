# 099 - Progress

Updated: 2026-12-23 02:40 UTC

## State

Part, SPI slave, ALERT, example, docs and tests are done. The full run before the merge is open.

## Next step

Review, full run, merge.

## Decisions and assumptions

- 2026-12-23: the slave is a small decoder in the core (`power_monitor::spi`), not a state machine. 229
  builds the general one.
- 2026-12-23: SDO and ALERT are switches of the circuit that only the monitor changes. The solver stays
  as it is.
- 2026-12-23: a step ends at each edge of CS, and of SCLK while the part is selected, as for a voltage
  switch. ALERT adds a point at each end of a conversion. Circuits without such pins keep their steps.
- 2026-12-23: `[registers.spi]` and `[registers.alert]` are optional tables of the model
  `power_monitor_20bit`. A second model name would change the text of an existing test.
- 2026-12-23: ALERT works (limits, conversion ready, latch, polarity). R1 asks for the pin, and a pin
  without a function would mislead. 238 can use `[registers.alert]`.
- 2026-12-23: the core of 098 got only additions: `CNVR`, `APOL`, `alert_pulls_low`.
- 2026-12-23: a write counts and a read clears flags at the last falling edge of SCLK. A frame that is cut
  changes nothing (assumed).
- 2026-12-23: the clock notice comes once per instance. A clock up to 0.1 % above the maximum counts as
  the maximum, because edge times are rounded.
- 2026-12-23: `<ref>` in the notice is the instance name of the netlist in lower case, `xu1`, as in the other
  messages. The eval example has `U1`.
- 2026-12-23: `lohuwika run` and `lohuwika test` print `SimResult::notices`. Before, nothing printed them.
- 2026-12-23: values inside of the data sheet limits, assumed: SDO 30 Ohm, ALERT 100 Ohm, inputs 10 MOhm.
- 2026-12-23: C4 reads the ID of the 098 part through the Rust interface. Its I2C pins come with 238.

## Data sheet

Checked against SLYS023A (revision A, May 2022): frame, sampling edges, SDO high impedance, 10 MHz,
levels 1.2 V and 0.4 V, device ID 2291h, ALERT bits. The list with sections and the list of assumptions
are in `docs/api/power-monitor.md`.

## Rejected approaches

- Pin drivers of 057 for SDO: their resistance is always there, so no high impedance.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test power_monitor_spi` (C3 to C9) | 12 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck --test registers` (C2) | 5 passed; 0 failed |
| `cargo test --release -p lohuwika-core --lib power_monitor` | 17 passed; 0 failed |
| `lohuwika-libcheck check --deny-warnings library/` (C1) | 44 files: 0 errors, 0 warnings |
| `lohuwika library-test library` (C1) | 55 passed, 0 failed, 4 parts skipped (229) |
| `cargo test -p lohuwika-core -p lohuwika-spice -p lohuwika-cli -p lohuwika-cosim`, without medium and slow | 1798 passed; 0 failed; 5 ignored |
| `cargo test -p lohuwika-libcheck -p lohuwika-libformat` | 0 failed |
| clippy, whole workspace | clean |

## Test changes

None. `crates/lohuwika-libcheck/tests/registers.rs`: its helpers take the part id now, all old checks
are the same.

## Open problems

- Not compared with a real chip.
- No run with firmware as master (`--cosim`).
- `lohuwika robust` does not print the notice.
- No test compares `spi_master.inc` with the output of `spi_master.py`. CI needs no Python so.
