# 328 - Progress

State 2026-12-31: code, tests, docs done. Clippy clean. Next: batch with 378, full run, CI.

- The curve of each winding holds only its leakage flux; `Circuit::cores` adds the common flux. So every place that asks "has this inductor a curve?" stays right.
- Table = first winding with the other one open. Winding 2 has `n = sqrt(L2 / L1)` turns: same ampere-turns.
- `|k| = 1`: allowed in `Circuit::couple_saturating`; the library still refuses it (E1371, open decision of 369 for `K`).
- C3: old and new program give the same bytes for a part without a table and a `K` line (`.tran` trapezoid, gear, `uic`, `.ac`, `.op`).
- The new netlist tests fail with the old `lohuwika-spice` (seen).
- Test changes TC-328-1 to TC-328-3: old expectations fail with the new code (seen).
