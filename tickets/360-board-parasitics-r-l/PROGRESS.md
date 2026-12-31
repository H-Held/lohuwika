# 360 - Progress

- Base commit: `a40cba99`.
- 2026-12-31: all of R1 to R6 done. New module `lohuwika_layout::parasitics` (`find` gives a tree per net), in `lohuwika_spice::board`
  the trait function `CoilSource::traces`, in the command line `boards.rs` between both. Tests: `lohuwika-layout` `tests/parasitics.rs`,
  `lohuwika-spice` `tests/board.rs`, `lohuwika-cli` `tests/board_parasitics.rs`.
- For 362 (coupling) and 361 (capacitance): `NetTree` has nodes and branches, `NetCopper`/`CopperBranch` carry them into the netlist,
  each branch is an inductor `l<net>#<k>`. The current of a branch per cell exists in `solve` (`Flow::common`) and is dropped after its energy
  is computed: 362 keeps it.

## How

1. 1 A from every part to the first one, with the solver of `dc`. All pads of a part on the net are joined by 1 nOhm.
2. Tree by neighbour joining from the resistances between the parts. Branches below 0.1 % of the largest resistance fall away, but
   two parts stay two nodes. So a chain is one branch without a step of its own (R4).
3. Current of a branch: what the currents over it have in common. Its magnetic energy is the inductance, as in `coil`.
4. The cells of a track get the conductivity that gives the drawn width (`width.rs`). Without it a track of 0.5 mm on the default grid of 0.1 mm
   has 6 cells and 17 % too little resistance.

## Decisions (assumed)

- An element is the part with its name, or with the name behind its first letter. Pins and pads match through the net, not the number.
- An element without a part leaves its net ideal (R6). So a source needs a subcircuit with the name of a connector.
- Parts of the board that the netlist does not have: no warning. The ticket names only the other direction.
- `full` lists nets that only the board has, as `ideal: not in the netlist`.
- E1550 is checked with `selected` and `full`, not with `off`: `off` must stay byte-identical.
- A loop is approximated by a tree. The table names the error above 2 %.
- Copper of a net with a used `coil=` stays ideal: it would count twice.
- Traces have no tolerance and no faults.
- E1484 also above 30 million cells times parts, about 500 MB.
- The text of E1489 for a wrong line names the new option: TC-360-1.

## Not in this ticket

- Coupling between branches of one net and between nets (362), capacitance (361), skin effect.
