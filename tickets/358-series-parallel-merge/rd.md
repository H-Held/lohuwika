# 358 - Merge resistors in series and capacitors in parallel before a transient

- Status: in-progress
- Difficulty: hard (rewrites the circuit of a run: wrong bookkeeping gives wrong results without an error)
- Task: ENG-20
- Requested by: Henry (2026-12-30)
- Locked by: H-Held
- Base: dev
- Branch: ticket/358-series-parallel-merge
- Merge into: dev
- Needs: none
- Related: 081, 167, 198, 325
- Decision: none
- Version impact: Y

## Goal

Every node is an unknown of the equations and every capacitor a device per step. A chain of 100 resistors costs 101
unknowns although one resistor does the same. With `.options reduce=1` such elements become one before the run when
nobody asks for their single values. The result table keeps all columns.

## Requirements

- R1: `.options reduce=1` switches the pass on, `reduce=0` and no option off. Off by default; without it every output
  keeps its bits. Another value is an error.
- R2: the pass works on the circuit of one run: after parameters, temperature and tolerances (`.step`, `--mc`, `--wc`)
  have given their values, before the matrix is planned. The circuit of the caller does not change.
- R3: two resistors in series become one when the node between them has exactly these two connections and is not
  needed: no `.save`, `.probe`, `.meas`, `.check`, `.fft` names it or the current of a resistor at it, no formula,
  controlled source or switch reads it, no limit or rating reads it or a resistor at it, no `.ic`.
- R4: resistors in parallel become one (needed for R3 in networks) unless the current of one is probed or rated.
- R5: capacitors in parallel become one when both nodes are equal and none is probed or rated. The initial voltage is
  a value of the nodes, so it is equal then.
- R6: the voltage of a left out node comes from the voltage divider. The table has the same columns in the same
  order as without the pass.
- R7: only `.tran`. All other analyses and runs the pass does not know are unchanged.
- R8: the program says how many elements were merged, or why none.
- R9: with and without the pass the results agree within the tolerance of the step control; with fixed steps in a
  linear circuit within a bound of the rounding error that is derived, not measured.
- R10: benchmark, median of at least 5 runs, release build: 100 R in series, 100 C in parallel, two realistic
  circuits.

## Edge cases and errors

- `.options reduce=2`: `<file>:<line>: error: .options reduce: expected 0 or 1`, exit 1.
- Nothing to merge: `notice: reduce: no element merged`.
- Shooting, period cache, pin or load drivers, monitors or state machines:
  `notice: reduce: circuit unchanged: <reason>`.
- Node that only leakage holds in the operating point: stays, because its own 1e-12 S to ground is part of the result.
- `uic`: the first row has the initial voltages, 0 V for a node without `.ic`.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/reduce.rs`: new, the pass.
- `crates/lohuwika-core/src/sim/circuit/table.rs`, `settings.rs`, `mod.rs`, `device.rs`: hook and option.
- `crates/lohuwika-spice/src/import/`: option, nets that are needed.
- `docs/api/reduce.md`, `docs/TEST_PAIRS.md`, `docs/TASKS.md`, `CHANGELOG.md`.

## Out of scope

- Inductors. In parallel the operating point does not define the share of each current, and the current of every
  inductor is a result column.
- Capacitors in series: the node between them has a charge of its own.
- Default on.

## Decisions and assumptions

- 2026-12-30: a node that nothing names is left out also without `.save`, and its column is calculated. The divider is
  exact, so leaving the circuit unchanged would only cost the gain. Consequence: `.save` is not needed for the gain.
- 2026-12-30: a signal that the netlist names blocks the merge as ordered, although the divider would be exact for it
  too. `--save` on the command line does not block: it only chooses columns, and stored results have to stay valid.
- 2026-12-30: no lock file and no board row on this branch; the coordinator adds the row at the merge.
