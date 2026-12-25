# 330 - Bug: `run` reports 2e10 V behind a diode with a B load, exit code 0

- Status: in-progress
- Difficulty: expert (solver, step control)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/330-step-control-runs-away
- Merge into: dev
- Needs: none
- Related: 325, 223
- Decision: none
- Version impact: Z

## Goal

A charged capacitor feeds a load through a diode. The load is a B source with a corner. With the automatic step the result is far from
physical, without a message. The highest source in the circuit is 5.15 V.

| Run | `bak1` | `bakm` |
|---|---|---|
| `lohuwika run runaway.cir` (dev, bb407c9f) | 4.43e7 V | 2.00e10 V |
| the same with `--max-step 10u` | 3.669 V | 4.8 V |
| ngspice-47 | 3.669 V | 4.799 V |

`runaway.cir`:

```
Step control runs away
.model ss34 d(is=2e-6 n=1.05 rs=0.04 cjo=300p)
V5 v5 0 PWL(0 5.15 1 5.15 1.001 0)
R14 bak sc 22
D12 sc bak ss34
Csc sc 0 0.45
.ic V(sc)=4.7 V(bak)=4.8 V(v5)=5.15
Cb bak 0 1m
Bl bak 0 I=min(max(v(bak) - 1, 0), 1)*0.3
.tran 0.2m 3 0 0.2m uic
.meas tran bak1 MIN V(bak) from=0.9 to=1.05
.meas tran bakm MAX V(bak) from=0 to=3
.end
```

Without `R14` the same netlist stops with `MNA singular or ill-conditioned matrix (t=0 s, dt=9.54e-11 s)`. With a resistor or an extra
diode from `v5` to `bak` instead, no run-away was seen.

## Requirements

- R1: `runaway.cir` gives `bak1` = 3.669 V and `bakm` = 4.80 V, each within 1 %, without `--max-step`.
- R2: A step that has not converged is never written as a result: smaller step, or a stop with a message that names the cause.
- R3: The netlist without `R14` runs, and `bakm` is 4.80 V within 1 %.
- R4: Results that were right do not change beyond the tolerances of the golden data and oracles.

## Edge cases and errors

- With `rs` and `cjo` of the diode set to 0, and with `--fixed-step`.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/transient.rs`, step control and Newton iteration (assumed).

## Out of scope

- The wrong voltage of 325, unless the cause is the same.

## Decisions and assumptions

- 2026-12-25: cause not investigated, only reproduced.
