# 212 - Progress

Updated: 2026-12-22

## State

Tests, oracle data, README done. Local checks pass. CI on the ticket branch is the full run.

## Next step

CI green, then merge.

## Decisions and assumptions

- 2026-12-22: 082 not merged (status ready). Step-size rule written into
  `crates/lohuwika-cli/tests/oracle/` as rd.md R2 says.
- 2026-12-22: R2 starts from `.tran ... uic`: state 0, DC input = exact step at t = 0, no rise-time term.
- 2026-12-22: results read from `--format bin` (every bit). CSV has 10 digits, not enough for 1e-9.
- 2026-12-22: `resistor_divider` has one part instance and one SPICE resistor. With two instances a
  common factor cancels: `resistance * 1.0001` in the part was not found.
- 2026-12-22: `capacitor_esr_step` with `rs` = 10 Ohm, not 1 kOhm: `esr * 1.01` was not found.

## Fault injection (library changed for one run, then restored)

Found, each alone: `esr * 1.01 + 0.001`, `dcr * 1.01`, `resistance * 1.0001`, `r_off * 1.001`,
opamp `a_ol * 1.001`, `r_out * 1.01`, `v_headroom * 1.0001`, `tau` / 1.01.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --test generic_targets` | `14 passed; 0 failed; 0 ignored` |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check` | pass |

Slowest test 0.61 s (release, median of 3).

## Test changes

None. New tests only.

## Open problems

None.
