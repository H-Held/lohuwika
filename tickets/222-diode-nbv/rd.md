# 222 - Diode breakdown knee `nbv`

- Status: ready
- Difficulty: medium (one parameter in a known equation, ngspice cross-check)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/222-diode-nbv
- Merge into: dev
- Needs: none
- Related: 218
- Decision: none
- Version impact: Y

## Goal

Zener knee cannot be shaped like in ngspice (`nbv`). Add `nbv` to `D`. Source: gap list of the Lichtmodul v1.3 part library (Henry, 2026-12-21), item L9.

## Requirements

- R1: `D` model parameter `nbv` (default = `n`, so old models unchanged),
  breakdown current uses emission coefficient `nbv` as in ngspice.
- R2: Reverse I(V) around `bv` (21 points) equals an ngspice run of the same
  model ≤ 1e-6 relative (offline CSV in test folder).
- R3: Without `nbv`: all existing tests and golden data unchanged.
- R4: `library/SPEC.md` 9.2 and `crates/README.md` list `nbv`.

## Edge cases and errors

- `nbv <= 0`: `E0545` `diode <model>: nbv must be > 0`, exit 1.

## Affected areas

- `crates/lohuwika-spice/`, `crates/lohuwika-core/src/sim/` (diode), `library/SPEC.md`, test data

## Out of scope

- Temperature of `bv` (218).

## Decisions and assumptions

- 2026-12-21: exit 1, not 2: `lohuwika --help` defines 1 = netlist or simulation error, 2 = invalid command line.
- 2026-12-21: default `nbv = n` like ngspice (assumed). Code E0545 free on 2026-12-21 (assumed).
