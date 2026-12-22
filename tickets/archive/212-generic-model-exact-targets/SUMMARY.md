# 212 - Summary

- Result: 14 tests compare the engine with exact values for adapted generic parts:
  `generic_opamp` (DC gain, buffer step, rail limit, parameter sets, unknown override) and
  resistor, capacitor, inductor, switch. All pass. No engine bug found, no engine or library change.
- Merged into: dev
- Version impact: none
- Last complete progress: commit `18ae2e8`, `tickets/212-generic-model-exact-targets/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | Step-size rule of 082 written into `crates/lohuwika-cli/tests/oracle/README.md` | 082 not merged; rd.md R2 allows it |
| 2026-12-22 | R2 starts from `.tran ... uic` | exact step at t = 0, no rise-time term |
| 2026-12-22 | Results read from `--format bin` | CSV has 10 digits, not enough for 1e-9 |
| 2026-12-22 | `resistor_divider`: one part, one SPICE resistor | two parts cancel a common factor; `resistance * 1.0001` was not found before |
| 2026-12-22 | `capacitor_esr_step`: `rs` = 10 Ohm | with 1 kOhm `esr * 1.01` was not found |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --test generic_targets` | `14 passed; 0 failed; 0 ignored` |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check` | pass |
| CI on `18ae2e8` (full run: Linux, Windows, cargo deny) | pass |

Slowest test 0.61 s (release, median of 3), limit 2 s.

Fault injection, library changed for one run, each fault alone, all found: `esr * 1.01 + 0.001`,
`dcr * 1.01`, `resistance * 1.0001`, `r_off * 1.001`, opamp `a_ol * 1.001`, `r_out * 1.01`,
`v_headroom * 1.0001`, `tau` / 1.01.

## Test changes

None. New tests only.

## Not verified, open points

- When 082 merges: use its step-size rule, drop the copy.
