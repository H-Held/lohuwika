# 069 - Summary

- Result: `lohuwika calc` with `trace-width`, `via`, `divider`, `led`, `rc`, each with `--json`. Errors E1080 to E1082. Docs: `docs/api/calc.md`.
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `4cbbc7d`, `tickets/069-cli-calculators/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | IPC-2221 formula in `lohuwika-layout` (`ipc2221.rs`) | 035 and 068 live there, the CLI depends on it |
| 2026-12-22 | `M` is mega, `m` milli (assumed) | design values, not netlist values; documented |
| 2026-12-22 | `divider`: larger resistor 10 kOhm to 100 kOhm, default series E24 (assumed) | usual range |
| 2026-12-22 | text output in ASCII units (`Ohm`, `um`) | Windows consoles |
| 2026-12-22 | one value too many in `rc`: usage error | no silent choice |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-cli --test calc_cli` | 12 passed; 0 failed |
| `docs_commands`, `trace_cli`, `cli` | 7, 7, 15 passed; 0 failed |
| expected values computed again in Python from the formulas | equal |
| CI on `4cbbc7d` (full run: Linux, Windows, cargo deny) | pass |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests of `field.rs`, which CI runs) | 1857 passed 0 failed 16 ignored |

eval.md: C1 to C14 pass.

## Test changes

None. New tests only.

## Not verified, open points

None.
