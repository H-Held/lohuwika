# Exact steps of linear circuits (`.options linexact=1`)

Ticket: LoHuWiKa#081. Off by default. With `.options linexact=1` a circuit that is linear as a
whole is solved with the exact solution of each step (matrix exponential), not with the
trapezoid rule. Any other circuit runs as without the option and says why on standard error.

```text
$ lohuwika run -o out.csv filter.cir          # filter.cir has .options linexact=1
$ lohuwika run -o out.csv rectifier.cir
warning: linexact: circuit not eligible: diode is not linear
```

## Switching it on

| Form | Meaning |
|---|---|
| `.options linexact=1` | exact steps when the circuit is eligible |
| `.options linexact=0`, no option | normal solver |
| `.options linexact=2` | `<file>:<line>: error: .options linexact: expected 0 or 1`, exit 1 |

In the crate: `Settings::linexact`.

## What changes

- **Steps:** every step is the largest step (`max_step`; in `lohuwika run`
  `min(tstep, (tstop - tstart) / 50)` or the `.tran` tmax). A corner of a source or a
  breakpoint ends a step. No step control, no rejected steps; output rows only at step ends.
- **Error:** the result at a step end is exact for sources that are linear inside the step,
  up to rounding (about 1e-10 relative on the circuits of the report). The normal solver has the
  error of its method and tolerances instead. Both agree within the engine tolerances on all
  golden circuits.
- **Time:** faster on small and dense linear networks with fast modes (filters, reduced
  models): -60 % and -68 % in the report. Slower on long sparse ladders (+445 % on a ladder of
  100 sections): the step map is a dense matrix. Report:
  [docs/design/081-exact-steps.md](../design/081-exact-steps.md).
- **Backend:** `SimResult::backend` is `linexact`.

## Eligible circuits

Resistors, capacitors, inductors (also coupled), ammeters, current probes, and independent
voltage and current sources with DC, pulse, PWL or trace waveforms. At most 400 unknowns.

Not eligible, with the reason after `linexact: circuit not eligible: `:

| Reason | Cause |
|---|---|
| `diode is not linear` (also `MOSFET`, `bipolar transistor`, `switch`, `gate driver`, `LED strand`, `behavioural or controlled source`, `saturable inductor`, `nonlinear charge`) | a nonlinear part |
| `sine source is not piecewise linear`, `interference source is not piecewise linear` | a source that is not linear between its corners |
| `pin or load drivers`, `monitors or state machines`, `junction charges` | parts the exact map cannot hold |
| `initial voltages with an operating point` | `.ic` without `uic` |
| `more than 400 unknowns` | size |
| `singular matrix (capacitor loop with a voltage source, or inductor cut set with a current source)` | no unique solution of the state |
| `singular DC matrix (node without DC path to ground)` | for example a floating capacitor loop |

The circuit then runs on the normal solver; the result is the same as without the option.
