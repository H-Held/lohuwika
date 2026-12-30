# 221 - Summary

- Result: `M` elements with three nodes take `.model ... VDMOS`: gate resistance, nonlinear gate-drain charge, body diode, leakage, weak inversion. [docs/api/vdmos.md](../../../docs/api/vdmos.md).
- Merged into: dev, in one batch (221, 358, 359)
- Version impact: Y
- Last complete progress: commit `5db7a23f`, `tickets/221-power-mosfet-vdmos/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-30 | Built from devices of the engine, no new device kind | every analysis works without changes |
| 2026-12-30 | Element positions, defaults and signs measured with ngspice 46, no source text used | licence |
| 2026-12-30 | `ron`, `qg`, `mfg` and unknown parameters are errors | R1; ngspice only warns |
| 2026-12-30 | Channel noise and temperature left out with a message | not in the ticket |

## Measured against ngspice 46

Id(Vds) 4.1e-10, Id(Vgs) 9.8e-10, P-channel 4.3e-10 (limit 1e-6). Gate charge 9.5e-6 (limit 2 %). Leakage 1.0e-6 (limit 1 %).
80 kHz switching: 2.9 s (limit 10 s), load current 2.3767 A, ngspice 2.3768 A.

## Rejected approaches

- Switching test with `bv` and `tt` in the freewheel diode and no snubber: currents of 100 A and more without a meaning, in ngspice too.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` (batch of 221, 358, 359 with `dev`, Windows) | sum: 4114 passed; 0 failed; 20 ignored |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo test --release --locked -p lohuwika-cli --test vdmos` | 16 passed; 0 failed |

## Test changes

None.

## Not verified, open points

- A VDMOS runs on the general solver: the compiled solver refuses charge elements.
- `.op` with a voltage source above `bv` directly across a diode does not converge (`E1040`), also with a plain diode. Not caused by 221.
- Not run: Linux (CI), `cargo deny`.
- 223: K1 can use this model now, then its limit is 1 % again.
