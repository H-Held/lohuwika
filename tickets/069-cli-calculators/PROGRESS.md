# 069 - Progress

Updated: 2026-12-22

## State

All 5 calculators, docs, tests done. `docs/api/calc.md`.

## Next step

CI green, then merge. Then 068 uses `lohuwika_layout::ipc2221`.

## Decisions and assumptions

- 2026-12-22: formula in `lohuwika-layout` (`ipc2221.rs`): 035 and 068 live there, the CLI depends on it.
- 2026-12-22: `M` is mega, `m` milli (assumed): design values, not netlist values. Documented.
- 2026-12-22: `divider`: larger resistor 10 kOhm to 100 kOhm (assumed); default series E24 (assumed).
- 2026-12-22: text output in ASCII units (`Ohm`, `um`): Windows consoles.
- 2026-12-22: one value too many in `rc`: usage error, no silent choice.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-cli --test calc_cli` | `12 passed; 0 failed` |
| `docs_commands`, `trace_cli`, `cli` | 7, 7, 15 passed |

## Test changes

None.

## Open problems

None.
