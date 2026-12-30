# Merged elements before a transient (`.options reduce=1`)

Ticket: LoHuWiKa#358. Off by default. With `.options reduce=1` resistors in series, resistors in
parallel and capacitors in parallel become one element before the run. The result has the same
columns. The program says on standard error how many elements were merged:

```text
$ lohuwika run -o out.csv filter.cir          # filter.cir has .options reduce=1
notice: reduce: 2 of 5 elements merged (series resistors: 1, parallel resistors: 0, parallel capacitors: 1)
```

## Switching it on

| Form | Meaning |
|---|---|
| `.options reduce=1` | merge what the rules below allow |
| `.options reduce=0`, no option | every element as in the netlist; output bit for bit as before |
| `.options reduce=2` | `<file>:<line>: error: .options reduce: expected 0 or 1`, exit 1 |

In the crate: `Settings::reduce`, `Circuit::keep_net`, and the notice in `SimResult::notices`.

## Rules

The pass works on the values of one run: after parameters, `.step`, `--mc`, `--wc` and the
temperature, before the matrix is planned.

| Merged | When |
|---|---|
| Resistors in series | the node between them has exactly these two connections and nothing needs it |
| Resistors in parallel | same two nodes, neither current probed or rated |
| Capacitors in parallel | same two nodes, neither current probed or rated. An initial voltage belongs to the nodes, so it is the same |

The rules repeat until nothing changes: a network of resistors shrinks step by step.

A node stays when one of these is true:

- `.save`, `.meas`, `.check` or `.fft` names it, or the current of a resistor at it.
- `.probe`, `.save` or `.meas` names a pin current that is the current of an element at it.
- Anything but the two resistors is connected: also a formula, a controlled source, the control side of a switch, a
  gate or an ammeter.
- A rating or a limit of a library part reads it or an element at it.
- It has an `.ic`.
- Its leakage counts. The operating point has 1e-12 S to ground at every node. The nodes that are left out may change
  other voltages by at most a tenth of `reltol` together, estimated as the sum of `1e-12 S * R`, `R` the resistance of
  the best path from the node to ground. So a node that only blocked junctions or capacitors hold stays. With `uic`
  there is no operating point and no such limit.

Not merged: inductors (in parallel the operating point does not define the share of each current, and every inductor
current is a result column) and capacitors in series (the node between them has a charge of its own).

## Results

- **Columns:** a node that is left out has its voltage from the voltage divider, in every row. So `.save` is not
  needed for the gain. `--save` on the command line only chooses columns and keeps no node.
- **Difference:** the equations are the same up to rounding and the leakage above. The step control reads only nodes
  with a capacitor and inductor currents, none of them is left out. Rounding can still move a step, so the
  results agree within the tolerances of the step control, not bit for bit.
- **First row with `uic`:** 0 V at a node without `.ic`, as without the option.

## Analyses

| Run | Effect |
|---|---|
| `.tran`, also with `.step`, `--mc`, `--wc`, `--fast`, `--steady`, `.options linexact=1` | as above |
| `.tran` with `--shoot`, or with the period cache | circuit unchanged, notice with the reason |
| `.tran` with pin or load drivers, power monitors or state machines | circuit unchanged, notice with the reason |
| Co-simulation and `--power` (runs in pieces) | circuit unchanged, no notice |
| `.op`, `.dc`, `.ac`, `.noise`, `.pz`, `.hb`, `.loop` | circuit unchanged, no notice. `.noise` needs each resistor for its share |

Notices when nothing is merged: `reduce: no element merged`, or `reduce: circuit unchanged: ` with `periodic steady
state (shooting)`, `period cache`, `pin or load drivers` or `monitors or state machines`.

## Measurements

2026-12-30, laptop with 4 cores, release build. Medians in ms, `reduce=0` and `reduce=1` in turn, 9 runs each
(`cmos_l2_counter_decoder`: 5), no other measurement at the same time. CPU load by other programs 7 to 16 % (last
row: 2 to 43 %). `compute` is `compute_s` of `--timing`. Difference: largest / RMS, as a part of the peak of the column.

| Circuit | Merged | plan + solve 0 / 1 | compute 0 / 1 | Difference |
|---|---|---|---|---|
| 100 resistors in series, 1 capacitor | 99 of 102 | 3.08 / 1.32 | 3.92 / 2.23 | 2.0e-10 / 1.1e-11 |
| 100 capacitors in parallel, 1 resistor | 99 of 102 | 1.44 / 0.75 | 2.25 / 1.54 | 5.2e-10 / 1.7e-11 |
| `examples/pcb-coil` | 1 of 4 | 2.59 / 2.66 | 173.72 / 170.03 | 2.0e-12 / 2.0e-14 |
| `cmos_s2_nand_nor_logic` | 33 of 78 | 4.19 / 4.02 | 5.08 / 4.96 | 8.4e-10 / 3.6e-11 |
| `timer_l2_pwm_four_phase_buck` | 6 of 196 | 937.42 / 940.55 | 939.80 / 942.94 | 1.4e-02 / 3.5e-04 |
| `rc_l1_grid` (control) | 0 | 510.80 / 498.43 | 516.61 / 504.05 | 0 / 0 |
| `cmos_l2_counter_decoder` | 458 of 975 | 1648.37 / 1157.10 | 1656.14 / 1164.17 | 3.7e-03 / 6.3e-05 |

The control has the same work in both columns: differences of 3 % are noise. So most circuits gain nothing. Large
CMOS logic gains, because each gate brings its own capacitors to the same nets.

The 50 circuits of `scripts/bench/suite50`: 15 have something to merge. Without the option all 50 output files are
the same bytes as before this change. Of the examples only `pcb-coil` has something to merge.

The large differences are at switching edges, where rounding moves a step. For comparison, `reltol=1.001e-4` instead
of 1e-4 without the pass gives 6.7e-03 / 1.3e-04 for the counter and 6.8e-03 / 2.8e-04 for the four phase buck. With
`reltol=1e-5` the pass changes the buck by 4.5e-04 / 4.6e-06 only.

Repeat: `python scripts/bench/reduce/bench.py target/release/lohuwika --runs 9 --more <netlist> ...`
