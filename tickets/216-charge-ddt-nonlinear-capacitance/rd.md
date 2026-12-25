# 216 - Charge models: `ddt()` and nonlinear capacitance `Q(V)` in parts

- Status: in-progress
- Difficulty: expert (charge conservation in the integrator, Newton Jacobian, part format)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/216-charge-ddt
- Merge into: dev
- Needs: none
- Related: 221 (power MOSFET), 217 (opamp slew), 211 (charge and energy invariants)
- Decision: none
- Version impact: Y

## Goal

Parts cannot describe a capacitance that depends on voltage (Miller `Cgd` of a
power MOSFET, gate charge `Qg`), and expressions have no time derivative. Add a
charge element with `Q(V)` curve or expression and `ddt(x)` in part expressions,
charge-conserving. Source: gap list of the Lichtmodul v1.3 part library (Henry, 2026-12-21), item L3, L10.

## Requirements

- R1: Part format (SPEC section 9 and 15, schema): element `charge` between two
  pins with `q = <expression of V(a,b) and parameters>`. Current = dQ/dt,
  integrated as charge, not as C(V)·dV/dt.
- R2: `ddt(<expression>)` allowed in branch expressions of parts.
- R3: Charge conservation: nonlinear `q = c0*v + k*v^3` driven by a periodic
  source is integrated as charge: at every accepted point
  |∫i dt − (q(v(t)) − q(v(t1)))| ≤ 1e-12 C over 100 periods, ∫ by the
  trapezoid rule on the accepted steps from the first step after the start
  (t1).
- R4: Constant `q = C*v` gives the same waveform as a linear capacitor C,
  ≤ 1e-9 relative (plus 1e-12 V or A absolute), every time point.
- R5: Gate charge check: a part with `Qgs`, `Qgd(Vdg)` driven by a constant gate
  current I shows the Miller plateau; plateau length = Qgd/I within 1 %.
- R6: Docs: `library/SPEC.md`, `docs/api/library.md`, one example part.

## Edge cases and errors

- `q` not differentiable at a point (abs, step): Newton uses one-sided slope; no
  NaN. Test with `q = c*abs(v)`.
- `ddt` outside a part (netlist expression): `E0500` `ddt() is only allowed in part expressions`.
- `charge` element without `q`: `E0501` `charge element <name>: missing q`, file unchanged, exit 1.

## Affected areas

- `library/SPEC.md`, `library/schema/`, `crates/lohuwika-libformat/`, `crates/lohuwika-core/src/sim/` (charge stamp, integrator), `docs/api/library.md`

## Out of scope

- Opamp slew-rate (217). MOSFET model change (221). Temperature.

## Decisions and assumptions

- 2026-12-21: exit 1, not 2: `lohuwika --help` defines 1 = netlist or simulation error, 2 = invalid command line. `lohuwika-libcheck` uses 1 for errors found.
- 2026-12-21: charge element instead of only C(V), because C(V)·dV/dt does not conserve charge (assumed, standard practice).
- 2026-12-21: codes E0500, E0501 were free on 2026-12-21 (assumed).
- 2026-12-21: q(v) is a state function, so comparing Q after each period could not fail. Now the integral of the current is compared with q(v). Endpoint `C(v)·ΔV` at T/50 errs by about 1e-10 C per step, far above 1e-12 C (assumed).
