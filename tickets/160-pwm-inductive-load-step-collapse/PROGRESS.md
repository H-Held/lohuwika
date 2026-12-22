# 160 - Progress

State: finished, before the merge. Built on 223 (engine part) and 224.

- Cause: the LED strip lies between two inductors. Its nodes `b` and `n2` have a capacitance
  between them, none to ground. At small steps `L di/dt` there is rounding and grows with `1 / h`;
  the trapezoid rule keeps it with changing sign. The step control followed it.
- Fix: see `docs/api/transient.md`, "Small steps", and the diode rule for fixed steps.
- Rejected: one refinement of the linear solution in the last Newton attempt: 223 failed.
- Rejected: Euler step when any circuit leaves the small steps: golden case
  `models_time_breakpoint_without` got 335 samples, not 332. Now only with such nodes.
