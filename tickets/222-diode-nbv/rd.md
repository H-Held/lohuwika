# 222 - Diode breakdown knee `nbv`

- Status: in-progress
- Difficulty: medium (one parameter in a known equation, ngspice cross-check)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/222-diode-nbv
- Merge into: dev
- Needs: none
- Related: 218
- Decision: none
- Version impact: Y

## Goal

Zener knee shaped like in ngspice (`nbv`). The netlist import already reads
`nbv` for `D` (`import/elements.rs`, default 1.0; engine `circuit/mod.rs`).
Missing: part format, part builder, ngspice cross-check, E0545, SPEC. Source: gap list of the Lichtmodul v1.3 part library (Henry, 2026-12-21), item L9.

## Requirements

- R1: `D` model and part parameter `nbv`, default = `n` as in
  ngspice (today 1.0), breakdown current uses emission coefficient `nbv` as in ngspice.
- R2: Reverse I(V) around `bv` (21 points) equals an ngspice run of the same
  model ≤ 1e-6 relative (offline CSV in test folder). The engine thermal voltage
  is fixed at 0.02585 V: run ngspice with `.temp` and `tnom` = 26.82685 °C so
  its kT/q matches (assumed, verify with the ngspice constants).
- R3: Models with `n` = 1 or without `bv`: results unchanged, same bytes.
  Models with `n` != 1, `bv` and no `nbv` change; name this in `CHANGELOG.md`.
- R4: `library/SPEC.md` 9.2 lists `nbv` and parts pass it to the engine;
  `crates/README.md` keeps listing it.

## Edge cases and errors

- `nbv <= 0`: `E0545` `diode <model>: nbv must be > 0`, exit 1.

## Affected areas

- `crates/lohuwika-spice/`, `crates/lohuwika-core/src/sim/` (diode), `crates/lohuwika-libformat/src/part/spec.rs` (`D_PARAMS`), `crates/lohuwika-spice/src/parts/build.rs`, `library/SPEC.md`, test data

## Out of scope

- Temperature of `bv` (218).

## Decisions and assumptions

- 2026-12-21: exit 1, not 2: `lohuwika --help` defines 1 = netlist or simulation error, 2 = invalid command line.
- 2026-12-21: default is `n`, not 1.0: ngspice does so (`diosetup.c`: `DIObrkdEmissionCoeff = DIOemissionCoeff`), and the goal is the ngspice knee. In the library only `generic_led` (`n` = 2) has `n` != 1 with `bv`; golden data has none. Code E0545 free on 2026-12-21.
