# 065 - Stamp interface for 066 (noise) and 067 (pole-zero)

Code: `crates/lohuwika-core/src/sim/circuit/ac.rs`, `crates/lohuwika-core/src/sim/complex_lu.rs`,
`crates/lohuwika-math/src/complex.rs`.

## The system

`A(s) x = b`, `A(s) = G + s C` plus special parts, `s` in rad/s, for a sine `s = j 2 pi f`.

- **Unknowns** as in the transient: node `k` (1 and up, 0 is ground) is unknown `k - 1`, then the branch currents
  of `L`, `V`, `Bv` in device order (`transient::branch_unknowns`).
- **Node rows:** sum of the currents that flow out of the node into devices = 0, or = stimulus.
- **Branch rows:** `v(a) - v(b) - s L i - s M i2 = 0` (L), `v(a) - v(b) = stimulus` (V),
  `v(a) - v(b) - sum(slope * control) = 0` (Bv, with `exp(-s T)` for a delay).
- **Stimulus** (`Linear::drive`): a V adds to its branch row; an I from `a` to `b` takes from row `a` and adds to
  row `b`.

## Functions

| Function | Use |
|---|---|
| `Circuit::small_signal(&Settings) -> Result<Linear, AcError>` | operating point, then every device linear |
| `Linear::entries()`, `Linear::matrix(s, &mut values)` | sparse matrix for any complex `s`, for `ComplexLu` |
| `Linear::pencil() -> Option<&[(g, c)]>` | the entries of `G` and `C` for an eigenvalue solver; `None` with a delay or an `Admittance` |
| `Linear::drive(device, value, &mut rhs)` | right-hand side of one source |
| `Linear::sweep(stimulus, frequencies, row)` | node voltages, then the currents of `Circuit::current_names` |
| `Linear::operating_point()` | the unknowns at the bias, for noise currents such as `2 q I` |
| `ComplexLu::new`, `factor`, `solve` | `factor` returns the smallest pivot relative to its terms; below 1e-15 `sweep` calls the matrix singular |

## Rules for a device

- `Linear::device` has one arm per `Kind`, without a default. A new kind does not compile without its small-signal form.
- A device describes currents between its terminals (`Flow`) and entries of its branch row. Matrix and pin currents
  both come from it, so they cannot differ.
- Junction charges come from `Circuit::junctions`, not from the device arm.
- No form: `Circuit::no_small_signal(model)` gives E1161. Own function of the frequency:
  `Circuit::small_signal_admittance`.
- Time, slots of state machines and all waveforms are constant.

## Not there yet

- **066:** a solve with the transposed matrix (one solve per frequency for all noise sources). `ComplexLu` keeps
  `L`, `U` and both orders, so `U^T`, then `L^T` is enough. `Linear` is private about `bias.on` and the slopes; noise
  code belongs next to it in `sim/circuit/`.
- **066:** the noise sources of parts (LoHuWiKa#230) are waveforms and silent here. Their density must come from the part.
- **067:** a dense or sparse eigenvalue solver. Delays have no finite list of poles: refuse them (`pencil()` is `None`).
