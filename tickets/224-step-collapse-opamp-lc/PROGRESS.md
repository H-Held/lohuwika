# 224 - Progress

State: finished, before the merge.

- Cause: with `abstol=1e-12` the step control followed the rounding of node voltages (up to
  2e-11 V in this 24 V circuit). Smaller steps make that noise larger (current of a capacitor:
  `C / h` times the last bit), so the step fell to 1e-13 s and stayed there. The opamp model is
  not involved.
- Fix: local error of a node voltage at least 1e-11 V; 16 instead of 4 sign patterns in the
  rounding estimate of LoHuWiKa#170 (all 4 had opposite signs at `ledp` and `kat`).
- Rejected: floor 1e-9 V or 1e-10 V: other step pattern in `kcl_mos_switch`, residual 5e-15 A at
  a limit of 4e-15 A (rounding, see 245). Limit not touched.
- Rejected: floor in Newton's method too: not needed, makes the solution less exact.
