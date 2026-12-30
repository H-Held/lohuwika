# Engine architecture

This is an overview of the simulator crates in `crates/` (see [crates/README.md](../crates/README.md)).
Details of each function are in the rustdoc comments (`cargo doc --workspace --open`).

The engine was ported from a C++ implementation (phases R0 to R4 of
[RUST_MIGRATION.md](RUST_MIGRATION.md)). Source comments that name C++ files such as
`engine/src/io/spice_lexer.cpp` refer to the last commit that still contained them; see the
migration plan.

## Data flow

```text
SPICE netlist (.cir)
   |  netlist::read_spice_file()     logical lines, includes, .lib sections, comments
   v
netlist::Deck
   |  netlist::flatten()             .param scopes, .model, subcircuit expansion,
   |                                 expressions parsed and resolved, report of
   v                                 unsupported constructs
netlist::FlatNetlist
   |  import::build_simulation()     elements -> Circuit calls, .tran/.options/.ic ->
   v                                 Settings; every unsupported item is an error
import::Simulation (Circuit + Settings)
   |  Circuit::run()                 MNA assembly, Newton, time-step control
   v
SimResult                            samples of node voltages and probed currents
   |  lohuwika-cli                     CSV on standard output or in a file;
   |                                 .meas table on standard error, exit 3 on a failed .check
```

`netlist` and `import` are modules of `lohuwika-spice`; `Circuit`, `Settings` and `SimResult`
are in `lohuwika_core::sim::circuit`. Programs can also build a `Circuit` directly through its
API and skip the netlist layer; most tests do this.

## Modules

| Crate | Module | Responsibility |
|---|---|---|
| lohuwika-core | `version` | Version string. |
| lohuwika-core | `sim::circuit` | Device stamps, transient solver, result, netlist export as JSON (`describe_json`). |
| lohuwika-core | `sim::linear_solver` | Factor and solve the MNA matrix: dense LU, own sparse LU or `SparsePlan`. |
| lohuwika-core | `sim::sparse_lu` | Own sparse LU: minimum-degree order, left-looking LU with threshold pivoting, refactor with fixed pivots. |
| lohuwika-core | `sim::sparse_plan` | Fixed-structure sparse LU compiled to an operation list. |
| lohuwika-core | `sim::batched_plan` | The same operation list applied to many matrices at once (structure-of-arrays, SIMD); used by the batch benchmark. |
| lohuwika-core | `sim::plan_kernel` | Inner kernels of the two plans (unchecked indexing, SSE2 lanes). `unsafe` is limited to this module and its callers in `sparse_plan` and `batched_plan`; every block has a `// SAFETY:` comment. |
| lohuwika-core | `sim::linear_exact` | Near-exact propagator for linear systems `C x' + G x = B u(t)` with piecewise-linear inputs. |
| lohuwika-core | `dual` | Forward-mode dual numbers `Dual<N>` for exact Jacobians of behavioural sources. |
| lohuwika-core | `ext` | Double-double and 64-bit-significand arithmetic for reference values in tests (the C++ `long double`). |
| lohuwika-core | `firmware` | Digital pin events with jitter and Schmitt-trigger inputs; a building block for later co-simulation, not an emulator. |
| lohuwika-spice | `lexer`, `netlist` | Netlist reading and flattening with ngspice naming. |
| lohuwika-spice | `expr` | Expression parser, constant folding, compilation to a flat tape, evaluation on `f64`, double-double and `Dual<N>`. |
| lohuwika-spice | `import` | Mapping of a flattened netlist onto `Circuit` and `Settings`; `.meas`/`.check` parsing. |
| lohuwika-spice | `measure` | Evaluation of `.meas tran` on a `SimResult`, `.check` verdicts (LoHuWiKa#054). |
| lohuwika-cli | | The `lohuwika` command line tool, callable in-process for tests; run report files (`report`, LoHuWiKa#055). |
| lohuwika-layout | | Layout analysis of saved KiCad 10 boards: own s-expression reader, board model, config, stable JSON, baseline compare; tool `dc` (module `dc`: copper grid, conjugate gradients, PNG writer); tool `field` (module `field`: hotspots, PNG per layer, HTML viewer with inline JavaScript); tool `coil` (modules `coil`, `inductance`: energy of the current with partial inductances, values for `.board` in netlists, see [api/pcb-coils.md](api/pcb-coils.md)); see [api/layout.md](api/layout.md). Module `mech`: board eigenfrequencies (Mindlin plate, banded subspace iteration), see [api/mech.md](api/mech.md). |
| lohuwika-trace | | Trace log of tool calls (JSON lines), `stats` and `compare`; see [api/trace.md](api/trace.md). |
| lohuwika-mcp | | MCP server `lohuwika-mcp` (stdio, HTTP on 127.0.0.1): KiCad IPC client (NNG REQ, own protobuf code), version checks, session and owner tokens, control channel, permission levels; see [api/mcp.md](api/mcp.md). |

## Transient solver

`Circuit::run()` assembles the MNA system (node potentials plus one branch current per
voltage source, inductor and behavioural voltage source) and integrates it in time.

- **Integration methods:** backward Euler, trapezoid (default) and variable-step BDF2. After
  source edges, breakpoints and switching events the solver restarts with a short backward
  Euler step.
- **Nonlinear devices** (diode, BJT, MOSFET, behavioural sources, LED strand) are linearised
  in a Newton iteration. Behavioural sources get exact gradients through `Dual<N>`; others
  fall back to finite differences. Junction and diffusion charges are integrated
  charge-conserving with the circuit's method. A GMIN of 1e-12 S is placed across nonlinear
  branches and the node-voltage change per Newton iteration is limited.
- **Step control:** fixed steps of `Settings::max_step`, or adaptive steps with a local
  truncation error estimate. `LteMethod::StepDoubling` (default) compares one full step with
  two half steps; `LteMethod::Predictor` compares the trapezoid result with a quadratic
  extrapolation and needs one solve per step. Only charge-storage unknowns (capacitor nodes,
  inductor currents) enter the estimate, as in SPICE.
- **SPICE-like Newton settings** (all opt-in, library defaults keep the historical results
  bit for bit): iteration limit per attempt (`newton_max`, SPICE ITL4), step cut after a
  failed attempt (`newton_cut`), a Newton start extrapolated from the last two points
  (`predict_guess`), the charge tolerance `lte_chgtol` (SPICE CHGTOL) and a truncation
  error factor `trtol`. `lohuwika run` enables the predictor estimate, `newton_max = 10`,
  `newton_cut = 8` and `predict_guess` for adaptive runs. If the smallest step still fails, it
  gets one more attempt with 200 iterations before the run stops: nodes without a capacitance
  (inside a diode string) are as far from their solution in a short step as in a long one.
  In this attempt an update that no longer shrinks counts as converged if the rounding of the
  equations explains it (node voltages: at most 0.1 mV): at a step of 1e-16 s the last bit of a
  node voltage is a visible current in a large capacitance. If that fails too, the step gets a try
  with backward Euler from the last point (LoHuWiKa#252). With the other
  unknowns below, a junction moves in this try freely up to 0.4 V, and only from there by 0.3 V per iteration:
  the end of a pause in a rectifier takes it out of 100 V in reverse (LoHuWiKa#325).
- **Small series resistors** (`basis.rs`, LoHuWiKa#281): `100 S + 1e-12 S` on the diagonal rounds 1 %
  of the leakage away, so a blocked diode with `rs=10m` moves its nodes by volts. When every other
  try failed, the rest of the run uses the voltages across the resistors as unknowns. The equations
  are the same, but the large conductance no longer meets the leakage. A run that converges can lose the
  leakage too, without a sign: it solves the rounded matrix (`leakage.rs`, LoHuWiKa#325). So both solvers sum
  the matrix over each group of nodes that small resistors join and only leakage can hold. If the last
  bit of the largest conductance hides more than a tenth of `reltol` of that sum, the step is repeated with
  the other unknowns. The groups are found once, before the run. All other runs keep the node voltages as unknowns, and
  their bits.
- **Tiny steps:** the error estimate looks at node voltages and inductor currents. After a step
  below 1e-5 of the maximum step is rejected, it looks at the voltages across capacitances and
  junctions instead, until the steps are above 1e-2 of the maximum step again. A node between
  a large capacitor and its small series resistance is only rounding at such steps, so shorter
  steps would never satisfy the tolerance.
- **DC operating point:** with `Settings::operating_point` a DC solution at t = 0 is solved
  first (capacitors open, inductors shorted).
- **Events:** switches and the gate driver change state at the interpolated crossing time
  of their control voltage; the step is shortened to land on it.

## Linear solvers

`LinearSolver` hides the backend behind `factor()` and `solve()`. `Settings::linear_backend`
selects it:

- `Dense`: partial-pivot LU on the full matrix.
- `Auto` (default): own sparse LU (`SparseLu`) when `n >= SPARSE_N_MIN` (8) and the stamped
  density is at most `SPARSE_DENSITY_MAX` (0.2), else dense LU. `Settings::prefer_sparse =
  false` forces dense LU.
- `Klu`: always the own sparse LU (dense LU only as fallback). SuiteSparse KLU is not used.
- Sparse LU: minimum-degree column order on `A + A^T`, once per pattern. The first matrix of a
  pattern is factored with threshold partial pivoting (diagonal kept while at least 0.1 times
  the largest candidate); this fixes pivot order and structure. Later matrices reuse both
  (refactor, no graph search). A pivot below 0.01 times the largest candidate of its column is
  bad: new analysis on the current matrix; if that fails too, dense LU factors this matrix.
  Stats: `sparse_symbolic_analyses`, `sparse_fallbacks`, `backend` `sparse-LU`.
- Thresholds, measured 2026-12-08 (Linux, LoHuWiKa#006): in the engine the sparse LU needed
  0.35 to 0.61 of the instructions of dense LU for the golden circuits with `n >= 23` and
  0.72 to 0.80 for `n` 8 to 12. On random patterns (strong diagonal, refactor plus solve,
  wall time) sparse LU was 0.5 to 0.96 of dense up to density 0.2 and `n <= 32`, and 1.2 to
  4.2 times slower for denser patterns or for `n >= 48` at density 0.12 to 0.15: random
  patterns fill in, MNA rows have few entries. Hence a fixed density limit of 0.2.
- `Plan`: `SparsePlan`. On the first matrix it chooses a pivot order, computes the fill-in
  and records the elimination as a flat list of multiply-subtract operations. Later matrices
  with the same pattern are factored by replaying that list without any search. If a pivot
  becomes too small relative to its build-time value, the plan is rebuilt or the dense LU
  takes over for that matrix.

The MNA buffers are shared across all steps of a run. The stamped pattern is the union over
the run, so it becomes constant once every device has stamped, and only touched entries are
cleared per Newton iteration. With `Settings::reuse_matrix` the LU factors are reused when
the matrix is exactly identical to the previous one.

## Expressions

`expr::parse_expression()` builds a tree; `resolve()` replaces parameters by constants and
renames nodes and devices to their flattened names; `fold()` evaluates constant subtrees;
`compile()` produces a `Tape` of postfix instructions with registers for repeated
subexpressions and a list of time breakpoints (from `u(time - c)`, `time > c`, ...).
`evaluate(tape, v)` is generic over `ExprScalar` and runs on `f64`, double-double
(reference values in tests) and `Dual<N>` (exact gradients), so a tape plugs into the
behavioural sources of `Circuit` without hand-written derivatives.

## Errors and diagnostics

- The netlist reader never drops input: every construct it cannot handle is a report entry
  (`unsupported`, `approximation`, `ignored`, `note`) with file and line.
- `build_simulation()` turns every `unsupported` entry into an error and rejects elements,
  model parameters and directives it does not implement.
- The engine returns `lohuwika_core::error::Error`: `Solver` for singular matrices or Newton
  failure, `InvalidArgument` for invalid device parameters. Parsers never panic on user
  input.

## Tests

`cargo test --workspace` runs every test. Reference values come from analytic solutions
(RC, RLC, diode and BJT equations), from independent re-implementations inside the test,
from values measured with ngspice and written into the test, and from the golden outputs of
the former C++ engine in [engine-golden/](../engine-golden/). The CLI tests run both
in-process and against the built binary. Tests marked `#[ignore]` compare directly with
C++ binaries built from the last C++ commit (see [RUST_MIGRATION.md](RUST_MIGRATION.md)).
