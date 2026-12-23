# 252 - Bug: Newton fails in a mains rectifier with an inductor and default diodes

- Status: in-progress
- Difficulty: expert (Newton convergence, all results must stay)
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/252-newton-fail-mains-rectifier
- Merge into: dev
- Needs: none
- Related: 072 (found there), 160, 170, 223
- Decision: none
- Version impact: Z

## Goal

A bridge rectifier with an inductor on the mains side and diodes without capacitance is a textbook
circuit. The run stops.

```spice
bridge rectifier, inductor on the mains side, voltage load
V1 s b SIN(0 325 50)
L1 s a 10m
D1 a p D
D2 0 b D
D3 b p D
D4 0 a D
V2 p 0 200
.model D D
.tran 30u 30m
.end
```

`simulation failed: Newton iteration failed; decrease max-step or relax tolerances (t=0.0110172482 s, dt=2.11e-11 s)`

Seen on 2026-12-22 with the branch of 072:

| Variant | Result |
|---|---|
| `--max-step 1u`, `--fixed-step`, `method=gear`, `rs=10m` | fails too |
| `cjo=100p` | runs |
| 1 MOhm from `a` and from `b` to ground | runs |

Idea (assumed): with all diodes off, only the leakage of the diodes sets the level of `a` and `b`.

## Requirements

- R1: The netlist above runs to 30 ms with default settings.
- R2: So does the variant with a load current: `V2` replaced by `I1 p 0 10`, `L1` 100 uH.
- R3: Cause found and written in `SUMMARY.md`.
- R4: Runs that work today keep their results: golden data and all existing tests.

## Edge cases and errors

- A circuit without a solution still stops with today's Newton message.

## Affected areas

- `crates/lohuwika-core/src/sim/`: Newton, step control.
- `crates/lohuwika-cli/tests/`: netlists as test data.

## Out of scope

- Loosened tolerances. Hidden parts that change the circuit without a message.

## Decisions and assumptions

- 2026-12-22: reference values come from the variant with `cjo=100p` and from the sum of the voltages, no ngspice needed (assumed).
