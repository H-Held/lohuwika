# LoHuWiKa crates

The Rust workspace of LoHuWiKa: the simulator core, the SPICE front end, the command line
tool `lohuwika` and the part library validator `lohuwika-libcheck`.

| Crate | Content |
|---|---|
| [lohuwika-core](lohuwika-core/) | Circuit, MNA assembly, linear solvers, devices, transient engine |
| [lohuwika-spice](lohuwika-spice/) | SPICE lexer, netlist reader and flattener, expressions, import onto `lohuwika-core`, measurements (`.meas`, `.check`) |
| [lohuwika-cli](lohuwika-cli/) | Binary `lohuwika` |
| [lohuwika-layout](lohuwika-layout/) | Layout analysis of saved KiCad 10 boards: `info`, DC current in the copper `dc`, current flow viewer `field` (see [docs/api/layout.md](../docs/api/layout.md)); board eigenfrequencies `lohuwika mech modal` (see [docs/api/mech.md](../docs/api/mech.md)) |
| [lohuwika-sexpr](lohuwika-sexpr/) | S-expression reader for KiCad files, used by `lohuwika-layout` and the KiCad import of `lohuwika-spice` |
| [lohuwika-trace](lohuwika-trace/) | Trace log of tool calls (see [docs/api/trace.md](../docs/api/trace.md)) |
| [lohuwika-libformat](lohuwika-libformat/) | Part library data model, TOML loading, validation |
| [lohuwika-libcheck](lohuwika-libcheck/) | Binary `lohuwika-libcheck` (see [library/README.md](../library/README.md)) |

What the engine contains:

- Devices: resistor, capacitor, inductor, independent voltage and current sources (DC,
  PULSE, SIN, PWL), diode (with breakdown, junction and diffusion charge), NPN/PNP
  (Ebers-Moll transport model with junction and diffusion charges), level-1 NMOS/PMOS,
  voltage-controlled switch, behavioural voltage and current sources with exact gradients
  (dual numbers), nonlinear charges `q(v)` integrated as charge (LoHuWiKa#216), a behavioural
  gate driver and a fitted LED-strand model.
- Integration: backward Euler, trapezoid, variable-step BDF2; fixed or adaptive steps with
  step doubling or a predictor error estimate; breakpoints at source edges.
- Linear solvers: dense LU with partial pivoting and a fixed-structure sparse LU
  (`SparsePlan`).
- SPICE input: netlist reader with includes, `.lib` sections, `.param` scopes and subcircuit
  flattening, an expression parser compatible with ngspice B sources, and the mapping of the
  flattened netlist onto the simulator.

The architecture is described in [docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md).

Status: early. Interfaces and file formats will change before version 1.0.

## Building

Requirements: a stable Rust toolchain (1.80 or newer) from [rustup](https://rustup.rs/).
The commands below are run from the repository root; the build directory `target/` is not
tracked.

```sh
cargo build --release
```

The binaries are `target/release/lohuwika` and `target/release/lohuwika-libcheck` (`.exe` on
Windows). On Windows both the MSVC toolchain (`x86_64-pc-windows-msvc`, needs the Visual
Studio C++ build tools) and the GNU toolchain (`x86_64-pc-windows-gnu`, needs no Visual
Studio) work. For the GNU toolchain, read the
[linker note](../docs/TESTING.md#windows-gnu-linker) before running the tests.

## Running the tests

```sh
cargo test --workspace
```

The tests cover the solvers, device models, integration methods, the expression parser,
netlist flattening, the command line tool and the library validator. Engine results are
compared with the reference data in [engine-golden/](../engine-golden/), which the former
C++ engine produced. The command line tests run both in-process and against the built
`lohuwika` binary; the negative cases check the exit code and the exact error text.

Before every commit, also run:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check
```

## Command line usage

```text
lohuwika [--trace <dir>] <command>
lohuwika run [options] <netlist>   simulate a SPICE netlist (.tran) and print CSV
lohuwika robust <netlist> [options]
                                 open, short and drift of every part, one at a time
lohuwika layout <tool> <board.kicad_pcb> [options]
lohuwika trace stats <file|dir> [--json]
lohuwika trace compare <old> <new> [--json] [--fail-above <percent>]
lohuwika --version [--json]        print the version; --json: also api, protocol, library format
lohuwika --help                    print the help

Options of run:
  -o, --output <file>   write the CSV to <file> instead of standard output
  --fixed-step          fixed steps of the .tran maximum step instead of adaptive steps
  --op-out <file>       also write the DC operating point as CSV (name,value,unit)
  --report json|junit <file>
                        also write a run report (docs/api/report.md); may repeat
  Measurements in the netlist (docs/api/measurements.md): .meas tran <name> ...
  (max, min, avg, rms, pp, integ, find, trig/targ, duty) and .check <name>
  [min=<v>] [max=<v>]; table on standard error, exit code 3 when a .check fails.
  DC operating point: a netlist with .op and without .tran prints the CSV
  name,value,unit (node voltages, voltage source currents) instead of the transient.
```

`lohuwika robust circuit.cir [--faults open,short,drift] [--drift <percent>] [--parts <list>]
[--json <file>] [--threads <n>]` changes one part at a time and reports which fault breaks
which `.check`: [docs/api/robust.md](../docs/api/robust.md).

`lohuwika layout info board.kicad_pcb` reads a saved KiCad 10 board; options, config file,
JSON format and baselines: [docs/api/layout.md](../docs/api/layout.md).

`--trace <dir>` (or env `LOHUWIKA_TRACE=<dir>`) records every call as a JSON line; format and
the two `trace` commands: [docs/api/trace.md](../docs/api/trace.md).

Example netlist `rc.cir` (an RC low-pass with a time constant of 1 ms driven by a 1 V step).
As in every SPICE netlist, the first line is the title and is not read as an element.

```spice
* RC low-pass
V1 in 0 PULSE(0 1 0 1n 1n 1 2)
R1 in out 1k
C1 out 0 1u
.tran 10u 5m
.end
```

```sh
target/release/lohuwika run rc.cir -o rc.csv
```

The CSV has one column for the time, one per node voltage (`v(<node>)`) and one per
voltage source and inductor current (`i(<name>)`, positive from the first node through the
element to the second, as in ngspice). Names are lower case. `.probe i(<instance>.<pin>)`
adds the current into a pin of a subcircuit or library part, positive into the part
([docs/api/measurements.md](../docs/api/measurements.md#pin-currents)).

```text
time,v(in),v(out),i(v1)
0,0,0,0
...
```

### Supported netlist subset

- Elements: `R`, `C`, `L`, `V`, `I` (DC, `PULSE`, `SIN`, `PWL`), `D`, `Q` (three nodes),
  `M` (level 1, bulk tied to source; power MOSFET `VDMOS` with three nodes), `S`, `B` (`V=` or `I=`), `E` and `G` (gain or
  `value=`/`cur=` expression), subcircuits (`X`, `.subckt`, `params:`).
- Model parameters: diode `is n bv ibv nbv cjo m vj fc tt rs` (`nbv` defaults to `n` as
  in ngspice; `nbv` <= 0 is `E0545 diode <model>: nbv must be > 0`) and `eg xti tnom`; BJT
  `is bf br nf cje vje mje cjc vjc mjc fc tf tr rb re rc`. A series resistance
  (`rs`, `rb`, `re`, `rc`, ohm, default 0, not negative) above 0 adds an internal node
  with the ngspice name (`d1#internal`, `q1#collector`, `q1#base`, `q1#emitter`); it
  appears as a `v(...)` column after the netlist nodes.
- `VDMOS` parameters: `nchan pchan vto kp lambda theta mtriode ksubthres subshift rd rs rg rds cgs
  cgdmin cgdmax a is n rb bv ibv nbv cjo vj m fc tt`, names and defaults of ngspice
  ([docs/api/vdmos.md](../docs/api/vdmos.md)). `cgdmin` above `cgdmax` is E0540, `kp` <= 0 is E0541.
- Directives: `.tran tstep tstop [tstart [tmax]] [uic]`, `.options reltol= abstol=
  method=trap|gear|euler`, `.ic v(node)=value`, `.param`, `.model`, `.include`, `.lib`,
  `.probe i(<instance>.<pin>)`, `.op`, `.dc` ([docs/api/dc-sweep.md](../docs/api/dc-sweep.md)),
  `.ac` ([docs/api/ac-analysis.md](../docs/api/ac-analysis.md)), `.loop`
  ([docs/api/loop-gain.md](../docs/api/loop-gain.md)), `.noise`
  ([docs/api/noise-analysis.md](../docs/api/noise-analysis.md)), `.pz`
  ([docs/api/pole-zero.md](../docs/api/pole-zero.md)), `.hb` ([docs/api/hb.md](../docs/api/hb.md)), `.temp`
  ([docs/api/temperature.md](../docs/api/temperature.md)), `.end`; measurements `.meas tran` and limits `.check`
  ([docs/api/measurements.md](../docs/api/measurements.md)).
- Without `uic` a DC operating point is computed first; with `uic` the transient starts
  from 0 V or from the `.ic` values.
- `.ic` on a node that no element uses is an error. Nodes without any DC path to ground
  (for example only a current source or a MOSFET gate attached) are reported by name
  before the run instead of a singular matrix.

Anything else (for example `K`, `J`, `T`, `i(...)` in the
expression of an element, model
parameters the engine does not implement) is reported as an error with file, line and
element name; nothing is ignored silently. Exit codes: `0` success, `1` netlist or
simulation error, `2` invalid command line, `3` a `.check` failed.

Example error:

```text
$ lohuwika run bad.cir
bad.cir:3: error: z1: element type not supported
```

## Benchmarks

`cargo run --release -p lohuwika-core --example bench_circuits` times the benchmark circuits
of the golden set, `cargo run --release -p lohuwika-core --example batch_bench` the batched
sparse LU. The comparison with the former C++ engine is in
[engine-golden/BENCHMARK.md](../engine-golden/BENCHMARK.md).

## Licence

See the repository [LICENSE](../LICENSE): Apache License 2.0 with the Commons Clause
condition. Every source file carries the SPDX identifier
`LicenseRef-Apache-2.0-with-Commons-Clause`.
