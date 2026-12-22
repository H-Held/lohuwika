# 078 - Laplace controlled sources (`laplace=`)

- Status: in-progress
- Difficulty: hard (expression in s to rational function, state-space stamps, transient/OP/AC consistency)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/078-laplace-source
- Merge into: dev
- Needs: none
- Related: 065 (AC uses H(jω) directly), 072 (`.asc` files use it), 079 (fit result becomes a Laplace source), ENG-17 (behavioural blocks)
- Decision: none
- Version impact: Y

## Goal

Describe a block (filter, controller, sensor, motor) directly as transfer
function H(s). Same syntax as LTspice so imported circuits run.

## Requirements

- R1: `E<n> <out+> <out-> <in+> <in-> laplace = <expr>` (voltage out, `V(in+,in-)` in) and
  `G<n> ... laplace = <expr>` (current out). Also `laplace = <expr>` with
  `value = {V(a,b)}` style input as LTspice allows (`E1 out 0 laplace = V(in)*1/(1+s)`)
  only if LTspice-compatible; builder documents the accepted forms.
- R2: `<expr>`: numbers, `.param` names, `s`, `+ - * / ^` (integer powers),
  parentheses. Expanded to N(s)/D(s) with real coefficients.
- R3: Optional pure delay factor `exp(-s*<T>)` (one, multiplied) realised as
  delay line in transient, exact phase in AC.
- R4: Transient: controllable canonical state-space realisation, states as
  extra MNA unknowns, same integration method as the engine. States are
  frequency-scaled (s' = s/w0, w0 = |a0/aN|^(1/N) for N/D with D = a0..aN s^N) so that
  orders up to 20 stay numerically usable. OP: H(0).
  AC (if 065 merged): exact H(jω).
- R5: Docs `docs/api/laplace.md`: syntax, limits, examples.

## Edge cases and errors

- Non-rational term (e.g. `sqrt(s)`, `exp(s)` other than R3): `error E1120: <element>: laplace expression is not a rational function of s: '<term>'`, exit 1.
- Improper (deg N > deg D): `error E1121: <element>: laplace numerator degree <n> above denominator degree <d>`, exit 1.
- D(s) = 0 polynomial: `error E1122: <element>: laplace denominator is zero`, exit 1.
- Pole with positive real part: warning `warning: <element>: unstable pole at <p> rad/s`, run continues.
- Degree > 20: `error E1123: <element>: laplace order <n>, limit 20`, exit 1.

## Affected areas

- `crates/lohuwika-spice/` (parse, polynomial algebra), `crates/lohuwika-core/` (stamps), docs, `CHANGELOG.md`.

## Out of scope

- Table/frequency-data sources (079 makes rational models from data).

## Decisions and assumptions

- 2026-12-09: Release: later (Henry). Error range E1120–E1129 (assumed).
- 2026-12-21: controllable canonical form up to order 20 without scaling spans coefficients of many decades (tau = 1 us: 1 to 1e-120); R4 requires scaled states, C15 checks it (assumed).
