// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika` command line front end (port of `engine/apps/cli`), callable in-process.
//!
//! Commands: `run [-o file] [--fixed-step] [--max-steps n] <netlist>`, `robust <netlist>`,
//! `layout <tool> <board>`, `live <board>`, `report`, `test`, `library-test <dir>`, `mech modal`, `route`, `trace stats`, `trace compare`,
//! `--version`, `--help` (full list: `lohuwika --help`); global option `--trace <dir>` (or env
//! `LOHUWIKA_TRACE`). Exit codes:
//! [`EXIT_OK`] (0), [`EXIT_INPUT`] (1: netlist or simulation error), [`EXIT_USAGE`] (2),
//! [`EXIT_CHECK`] (3: a `.check` failed, a library part was used outside its
//! limits, or `--ratings strict` found a violation).
//!
//! ```
//! let mut out = Vec::new();
//! let mut err = Vec::new();
//! let code = lohuwika_cli::run(&["--version".to_owned()], &mut out, &mut err);
//! assert_eq!(code, 0);
//! assert_eq!(String::from_utf8(out).unwrap(), "LoHuWiKa 0.1.0-dev\n");
//! ```

mod ac_cmd;
mod apply_cmd;
mod boards;
mod cache;
mod calc_cmd;
mod comm_cmd;
mod cores;
mod cosim_cmd;
mod csv;
mod dc_cmd;
mod emi_cmd;
mod fft_cmd;
mod fit_cmd;
mod hb_cmd;
mod heap;
mod html_report;
mod import_cmd;
mod interrupt;
mod layout_cmd;
mod live;
mod live_cmd;
mod many_file;
mod measure_cmd;
mod mech_cmd;
mod noise_cmd;
mod op_cmd;
mod outputs;
mod parts_cmd;
mod pdf_report;
mod period_cmd;
mod power_cmd;
mod progress;
mod pz_cmd;
mod ram;
mod ratings_cmd;
mod record_cmd;
mod report;
mod robust_cmd;
mod room;
mod route_cmd;
mod session_cmd;
mod shoot_cmd;
mod sidecar;
mod steady_cmd;
mod step_cmd;
mod table_file;
mod test_cmd;
mod timing;
mod trace_cmd;

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

use lohuwika_core::pattern::PatternSettings;
use lohuwika_core::period_cache::PeriodCacheSettings;
use lohuwika_core::sim::circuit::table::OUT_OF_ROOM;
use lohuwika_core::sim::circuit::{Method, RowSink, ShootSettings, Table};
use lohuwika_spice::import::{build_simulation, temperature_problem, ImportOptions};
use lohuwika_spice::netlist::take_file_read_time;
use lohuwika_spice::parts::PartLimit;

pub use csv::{format_g10, write_csv};
use ratings_cmd::{Found, Ratings};
use table_file::Format;

/// Shared `main` of every binary of this crate (`lohuwika`, `lhw` and the old-name alias):
/// runs [`run`] on the process arguments and flushes both streams.
pub fn run_main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();
    let code = run(&args, &mut out, &mut err);
    let _ = out.flush();
    let _ = err.flush();
    std::process::ExitCode::from(u8::try_from(code).unwrap_or(1))
}

/// Success.
pub const EXIT_OK: i32 = 0;
/// Netlist error or failed simulation.
pub const EXIT_INPUT: i32 = 1;
/// Invalid command line.
pub const EXIT_USAGE: i32 = 2;
/// At least one `.check` failed (LoHuWiKa#054).
pub const EXIT_CHECK: i32 = 3;

const USAGE_TEXT: &str = "Usage:
  lohuwika [--trace <dir>] <command>
  lohuwika run [options] <netlist>   simulate a SPICE netlist (.tran) and print CSV
  lohuwika run [options] <project.lohuwika.toml>
                                   the netlist of the project with its [[devices]],
                                   [[sweep]] and [tolerance] (docs/api/project.md)
  lohuwika convert <file> [-o <csv>] [--threads <n|auto>]
                                   turn a binary table (run --format bin) into CSV
                                   (docs/api/table-file.md)
  lohuwika import asc <file.asc> [-o <file.cir>] [--symbols <dir>]
                                   turn an LTspice schematic into a netlist
                                   (docs/api/import-asc.md)
  lohuwika import kicad <file.kicad_pro|file.kicad_sch> [-o <file.cir>]
                                   turn a KiCad 10 project into a netlist, read only
                                   (docs/api/import-kicad.md)
  lohuwika cache info|clear [<netlist>]
                                   size or removal of stored results (docs/api/cache.md)
  lohuwika robust <netlist> [options]
                                   open, short and drift of every part, one at a time:
                                   which fault breaks which .check (docs/api/robust.md)
  lohuwika layout <tool> <board.kicad_pcb> [options]
                                   analyse a saved KiCad 10 board (tools: info, dc, field,
                                   crossings, kelvin, loops, decoupling, stray,
                                   hf, thermal, coil, peec)
  lohuwika layout scenario <file.toml> [--out <dir>]
                                   current through parallel fuses until they blow, with the
                                   heat of the board (docs/api/layout.md)
  lohuwika live <board.kicad_pcb> --live <target> [options]
                                   watch a KiCad 10 board and send the layout checks, and a
                                   Monte Carlo analysis with values of the layout, after
                                   every change (docs/api/live.md)
  lohuwika session                   JSON-RPC on stdin and stdout: run a netlist step by step and
                                   change its values on the way (docs/api/session.md)
  lohuwika report <project|netlist|folder> --pdf <file> [options]
                                   PDF report of the check results (docs/api/report.md)
  lohuwika report <project|netlist|folder> --list-checks
                                   print the selectable checks with their source
                                   (--library <dir>: part library of the netlist)
  lohuwika test <project|folder> [--test <name>]... [--json] [-o <csv>]
              [--filter <text>] [--netlist <file>]
              [--library <dir>]... [--ratings warn|strict|off]
                                   run the [[tests]] of the project file (docs/api/test.md)
  lohuwika check-project <project|folder> [--library <dir>]... [--json]
                                   every check of run and test on the project file, its
                                   netlist and library, without a simulation; all problems
                                   (docs/api/project.md)
  lohuwika library-test <dir> [--part <id>]
                                   run the reference tests of a part library
                                   (docs/api/library.md)
  lohuwika mech modal <board.kicad_pcb> [options]
                                   eigenfrequencies of the board with part masses
  lohuwika route <board.kicad_pcb> [options]
                                   route the nets of a KiCad 10 board (PathFinder);
                                   writes <board>-routed.kicad_pcb
  lohuwika calc trace-width --current <A> [--delta-t <K>] [--copper-um <um>] [--inner]
  lohuwika calc divider --vin <V> --vout <V> [--series E12|E24|E96]
  lohuwika calc rc --r <Ohm> --c <F>  (or --f <Hz> instead of --r or --c)
  lohuwika calc led --vs <V> --vf <V> --i <A> [--series E12|E24|E96]
  lohuwika calc via --drill <mm> [--plating-um <um>] [--length-mm <mm>]
  lohuwika calc wire --current <A> --length <m> [--max-drop <V|%>] [--voltage <V>]
                [--material cu|al] [--temp <C>] [--round-trip]
  lohuwika calc awg --awg <n>  (or --mm2 <mm2>)
  lohuwika calc shunt --current <A> --range <V> [--power-margin <x>] [--series E12|E24|E96]
  lohuwika calc ripple --vin <V> --vout <V> --f <Hz> --l <H>  (or --ripple <A>)
  lohuwika calc decap --i-step <A> --dv <V> --t <s> [--f-max <Hz> --esl <H>]
                                   design calculators, values like 4k7 or 100n; --json:
                                   one JSON line (docs/api/calc.md)
  lohuwika comm check --protocol <p> --mode <m> --tx-baud <f> --rx-baud <f>
                [--config <file>] [--json]
                                   rates of sender and receiver against the timing
                                   tolerance (docs/api/comm-tolerance.md)
  lohuwika emi <result> --probe <node> [options]
                                   conducted emissions of a finished run (run -o) from
                                   150 kHz to 30 MHz against limit lines (docs/api/emi.md)
  lohuwika fit <netlist> --library <dir> --measurement <csv> --param <inst>.<param>...
               --target <probe>=<column>... [options]
                                   part parameters with which the simulation matches a
                                   measurement (docs/api/fit-parameters.md)
  lohuwika fit rational <data.csv> --order <n> [-o <model.cir>] [options]
                                   impedance or transfer curve over the frequency as a
                                   subcircuit for .tran (docs/api/fit-rational.md)
  lohuwika trace stats <file|dir> [--json] [--html <file>]
                                   calls, answer sizes, times and errors per tool
  lohuwika trace compare <old> <new> [--json] [--html <file>] [--fail-above <percent>]
                                   change of answer sizes per tool between two traces;
                                   --html: also write the report as an HTML page
  lohuwika --version [--json]        print the version; --json: version, api, protocol
                                   and library format as JSON (docs/api/VERSION.md)
  lohuwika --help                    print this help

Global options:
  --trace <dir>         write a trace of this call to <dir> (JSON lines, see
                        docs/api/trace.md); also env LOHUWIKA_TRACE=<dir>

Options of run:
  -o, --output <file>   write the CSV to <file> instead of standard output; <dir>/ with
                        .step, --mc, --wc: one file per run, <dir>/<run>.csv
  --format csv|bin      format of the -o file (default: csv); bin is packed without loss
                        (about 43 % of 8 bytes per value) and turned into CSV by
                        'lohuwika convert' (docs/api/table-file.md)
  --digits <n>          with --format bin: keep at least n significant digits, 6 to 17
                        (default: 17, every bit); time always exact
  --save <list>         write only time and these columns, e.g. v(out),i(l1); also
                        '.save v(out)' in the netlist; measurements see every signal
  --record all|none|checks|on-fail|pre-post=<x>,<y>
                        checks: write only time and the signals of the .meas lines, the
                        others need no memory; none: pass/fail mode, no waveform: each row goes to the .meas
                        lines and is dropped, so the memory does not grow with the
                        simulated time; only the table and the exit code, values as
                        with all (default: all; docs/api/measurements.md); on-fail: with
                        .step, --mc, --wc only the rows of runs with a failed .check;
                        pre-post: of these only x rows before and y after the row where
                        it fails (docs/api/table-file.md)
  --window <t1>,<t2>    write only rows from time t1 to t2; measurements still see the
                        whole run (docs/api/table-file.md)
  --steady <signal>|auto
                        tell when the circuit has settled and repeats its cycle, with the
                        period, as one line on standard error; the signal, e.g. v(out),
                        gives the edges, auto: the node with the most. Values do not
                        change (docs/api/steady.md)
  --steady-tol <rel>    largest change from cycle to cycle (default: 1e-3)
  --steady-abstol <x>   added to it, in V or A (default: 1e-6)
  --steady-cycles <n>   cycles in a row within the tolerance, n >= 2 (default: 3)
  --steady-stop         end the run when settled
  --steady-extra-cycles <n>
                        with --steady-stop: n more cycles first (default: 0)
  --period-cache        with --steady: simulate only a share of the periods after the
                        circuit has settled and replay the others; approximate, within the
                        tolerances of --steady; the first line of the CSV is then a comment
                        (docs/api/period-cache.md)
  --cache-q <1|3|10>    with --period-cache: replay when the circuit is within q tenths of
                        the tolerance of its steady state (default: 1)
  --cache-guard <x>     with --period-cache: share of the periods that is still simulated
                        and checks the replayed ones, 0 < x <= 1 (default: 0.05)
  --shoot <seconds|auto>
                        start in the periodic steady state with this period, without a
                        simulation of the start-up; time starts at 0, and the first line of
                        the CSV is a comment (docs/api/shooting.md)
  --shoot-iter <n>      with --shoot: at most n iterations (default: 20)
  --shoot-tol <rel>     with --shoot: largest difference between start and end of the
                        period (default: 1e-6)
  --ratings warn|strict|off
                        limits of parts (vmax=, imax=, pmax=, pavg= on R, C, L, D, Q, M,
                        V, I; [ratings] of library parts): default and warn print a table
                        of the exceeded ones, strict also gives exit code 3, off checks
                        nothing. Limits a library part declares (LoHuWiKa#177): exit code
                        3, with warn a warning (docs/api/ratings.md)
  --strict              a communication link outside of its timing tolerance gives exit
                        code 3 (docs/api/comm-tolerance.md)
  --thin <e>            drop rows that a straight line between kept rows gives back
                        within e * largest magnitude of the column + 1e-6, 0 < e < 1
  --cache               use a stored result if nothing that decides the values changed,
                        else simulate and store it (also '[simulation] cache = true' in
                        <netlist stem>.lohuwika.toml; docs/api/cache.md)
  --no-cache            no stored result, wins over --cache and the project file
  --reuse <file.bin>    take the result of an earlier 'run --format bin' if it fits
  --jobs <n>            .step, --mc, --wc: run n runs at once, one core each
                        (default: the allowed cores; docs/api/step.md)
  --mc <n>              Monte Carlo: n runs with random values of the toleranced R, C
                        and L (.tol, docs/api/tolerance.md); statistics and yield
  --seed <s>            with --mc: random numbers from seed s (default: printed)
  --live stdout|file:<path>|tcp:127.0.0.1:<port>
                        with --mc or .step: one JSON line per finished run and running
                        statistics every 250 ms; stdout: instead of the CSV there
                        (docs/api/live.md)
  --wc                  worst case: all corners of the tolerances, or with more than
                        1024 corners per measurement from its sensitivities
  --fixed-step          fixed steps of the .tran maximum step instead of adaptive steps
  --fast[=1|2|3]        fast mode, level 2 without a number: looser tolerances, larger
                        errors than normal (docs/api/fast-mode.md). Level 1 about 2.3,
                        level 2 about 2.6, level 3 about 3.0 times faster on long runs;
                        worst node error up to a few percent. A guard keeps oscillations
                        at 200, 100 or 50 points per period, yet resonators and
                        oscillators may drift. Not for oscillator frequencies, high-Q
                        filters or the final verification. Also .options fast=1|2|3
  --temp <degC>         circuit temperature of the resistors with tc1=, tc2=, diodes, MOSFETs and
                        parts, wins over .temp (default: 27; docs/api/temperature.md)
  --max-step <seconds>  largest time step, also with a unit (2u); wins over the .tran tmax
  --max-steps <n>       stop after n step attempts, n >= 1 (default: the larger of
                        3000000 and 100 * tstop / maximum step)
  --max-ram <size|auto> RAM for the results, e.g. 512M or 8G (K, M, G, T: times 1024);
                        rows above it go packed to a temporary file, the output does not
                        change. auto (default): 60 % of the free RAM. With --jobs one
                        budget for all runs, a run waits until its result fits. Also '[simulation] max_ram' in the project file
  --threads <n|auto>    at most n threads for the solver and the CSV, never more than
                        cores allowed for the process (default: threads of the project
                        file, else auto); the result is the same for any n
  --progress none|json  json: progress lines on standard error, one JSON object per line
                        with time, steps, remaining time and pattern (default: none;
                        docs/integration/PROGRESS_JSON.md)
  --progress-interval <seconds>
                        wall time between two progress lines, > 0 (default: 0.5)
  --timing              print phase times and peak memory as one JSON line on standard
                        error (docs/api/timing.md)
  --ac-format db|ri     columns of .ac: mag_db and phase_deg (default), or re and im
                        (docs/api/ac-analysis.md)
  --noise-detail        with .noise: one more column per element with its part of the
                        output noise (docs/api/noise-analysis.md)
  --hb-time <file>      with .hb: also write one period of every signal as CSV
                        (docs/api/hb.md)
  --op-out <file>       also write the DC operating point as CSV (name,value,unit)
  --fft-out <file>      spectrum of each .fft line as CSV (freq_hz,magnitude_db,phase_deg);
                        second line: <file>-2 and so on (docs/api/fft.md)
  --report json|junit|html <file>
                        also write a run report (docs/api/report.md); may repeat
  --report-signals <list>
                        curves of the HTML report, for example v(out),i(R1) (default:
                        the first 20 node voltages)
  --library <dir>       part library for X cards (directory with library.toml); may
                        repeat, later ones build on earlier ones (docs/api/library.md)
  --cosim <file.toml>   co-simulation with firmware endpoints (docs/api/cosim.md)
  --events <file>       with --cosim: write every pin event as a JSON line
  --power <file.csv>    power states of library parts over time (docs/api/power.md)
  Measurements in the netlist (docs/api/measurements.md): .meas tran <name> ...
  (max, min, avg, rms, pp, integ, find, trig/targ, duty, thd, snr, sinad, sfdr,
  enob) and .check <name>
  [min=<v>] [max=<v>]; table on standard error, exit code 3 when a .check fails.
  Spectrum: .fft <signal> [from=] [to=] [n=] [window=rect|hann|blackman] [fund=]
  prints THD, SNR, SINAD, SFDR and ENOB on standard error (docs/api/fft.md).
  DC operating point: a netlist with .op and without .tran prints the CSV
  name,value,unit (node voltages, voltage source currents) instead of the transient.
  DC sweep: .dc <source> <start> <stop> <incr> prints one row per value; source: V or
  I source, temp or param <name>; .meas dc measures over it (docs/api/dc-sweep.md).
  Small-signal analysis: .ac dec|oct|lin <points> <fstart> <fstop> with sources
  'ac <mag> [<phase>]' prints the frequency response of every node; .meas ac measures
  over it (docs/api/ac-analysis.md).
  Loop gain: .loop <probe> next to .ac prints the loop gain at a voltage source in the
  loop, phase margin and gain margin on standard error (docs/api/loop-gain.md).
  Noise: .noise v(<out>[,<ref>]) <source> dec|oct|lin <points> <fstart> <fstop> prints
  the noise density at the output and as a signal of the source, the noise over the whole
  range on standard error (docs/api/noise-analysis.md).
  Poles and zeros: .pz <in+> <in-> <out+> <out-> vol|cur pol|zer|pz prints the poles and
  zeros of the transfer function from the input to the output (docs/api/pole-zero.md).
  Harmonic balance: .hb <f0> <harmonics> prints amplitude and phase of every harmonic of
  the periodic steady state, without the time to get there (docs/api/hb.md).

Options of robust (docs/api/robust.md):
  --faults <list>       comma list of open, short, drift (default: open,short)
  --drift <percent>     drift of R, L, C and source values, > 0 and < 100 (default: 20)
  --parts <list>        comma list of parts (default: all parts except V and I sources)
  --json <file>         also write the result as JSON
  --threads <n>         variants run in parallel on n threads (default: all cores)

Options of layout (docs/api/layout.md):
  --config <file>       config file (default: lohuwika-layout.toml next to the board)
  --group <name>        only the entries of this config group
  --json                one JSON object instead of text
  --detail full|summary full (default) or totals, findings and the worst 10 entries
  --save-baseline       save the result as baseline next to the board
  --compare             compare with the saved baseline
  --loss-out <file>     dc: loss per grid cell (JSON header line, then f64 values)
  --png <file>          dc: image of the current density per copper layer
  --ipc-check           dc: compare every track width with IPC-2221
  --delta-t <K>         with --ipc-check: temperature rise, > 0 and <= 100 (default 10)
  --strict              with --ipc-check: exit code 3 when there are findings
  --png-dir <dir>       field: one image per copper layer in <dir>
                        thermal: folder for the images of --png-every
  --view <file>         field: interactive HTML viewer of the current flow
                        thermal: the same with the temperature and a time slider
  --ref-net <net>       field: net whose lowest voltage shows as 0 mV
  --suggest             kelvin: print config entries for the current shunts of the board
                        loops: list the pads of --nets per part
  --dc                  kelvin: sense errors from the DC current distribution
  --nets <n1,n2,...>    with loops --suggest: the nets
  --sim <file>          loops, stray: CSV of 'run' with the currents of the loops or inductors
  --assign <list>       decoupling: more capacitors with their IC, C5:U3,C6:U3
  --reference           decoupling: compare with the reference layout of the library part
  --apply               with --reference: move the capacitors there, in the KiCad that has the
                        board open, and save; a copy of the board file stays next to it
  --dry-run             with --apply: only say what would move
  --save-config         with --assign: write these entries into the config file
  --victims <list>      stray: nets to look at, FB,/SENSE (default: [[sensitive]] and [[kelvin]])
  --freq <list>         hf: frequencies in Hz, 1e3,1e6 or log:<from>:<to>:<per_decade>
                        field: also HF current, near field and EMC hotspots; 'default' is
                        1e3,1e6,1e7,1e8
  --t-end <s>           thermal: calculate the temperature over this time
  --steady              thermal: calculate the final state, after --t-end if both are given
  --csv <file>          thermal: temperatures, currents and energy balance of every time step
  --png-every <s>       thermal: an image of the temperature every so many seconds
  --reduce <order>      peec: states of the reduced model
  --ports <list>        peec: ports <plus>:<minus>,... of pads REF.PAD or [[dc_source]]/[[dc_sink]] names
  --fmax <hz>           peec: highest frequency of the error check (default 1e9)
  -o <model.cir>        peec: write the reduced model as a subcircuit

Options of live (docs/api/live.md):
  --live stdout|file:<path>|tcp:127.0.0.1:<port>
                        where the JSON lines go
  --checks <list>       comma list of decoupling, crossings, kelvin, stray (default:
                        crossings and those with entries in the config file)
  --config <file>       config file (default: lohuwika-layout.toml next to the board);
                        its [[live.param]] give elements of the netlist their values
  --netlist <file>      netlist for the Monte Carlo analysis; needs --mc
  --mc <n>              n runs after every change; needs --netlist
  --seed <s>            random numbers from seed s, the same after every change
                        (default: printed)
  --jobs <n>            n runs at once, one core each (default: the allowed cores)
  --library <dir>       part library of the netlist; may repeat

Options of report (docs/api/report.md):
  --pdf <file>          write the PDF report (A4) to <file>
  --checks <list>       comma separated names or patterns (*, ?) of the checks
                        (wins over [report] checks of the project file)
  --exclude <list>      checks to leave out (wins over [report] exclude)
  --date <ISO>          date on the title page, YYYY-MM-DDTHH:MM:SSZ (default: now)
  --watch               write the report again when an input changes; Ctrl+C ends
  --list-checks         print every selectable check and its source, sorted

Options of test (docs/api/test.md):
  --test <name>         run only this test; may repeat (default: all, in file order)
  --library <dir>       part library of the netlist (as run --library); may repeat
  --ratings <mode>      limits of library parts: strict (default) fails the test, warn
                        prints a line, off checks nothing
  --json                test report 1.1 as JSON on standard output instead of text
  -o, --output <file>   waveform CSV of the test run (as run -o); needs exactly one --test

Options of check-project (docs/api/project.md):
  --library <dir>       part library of the devices and the netlist; may repeat
  --json                problems as JSON (project check 1.0) on standard output

Options of import asc (docs/api/import-asc.md):
  -o, --output <file>   netlist file (default: standard output)
  --symbols <dir>       further folder with .asy symbol files, also more than once;
                        the folder of the schematic is always read

Options of import kicad (docs/api/import-kicad.md):
  -o, --output <file>   netlist file (default: standard output); never a KiCad file

Options of comm check (docs/api/comm-tolerance.md):
  --protocol <p>        uart, i2c, spi, usb, can or lin
  --mode <m>            for example 8N1, fast, full-speed; an unknown one prints the list
  --tx-baud <f>         rate of the sender, baud or Hz
  --rx-baud <f>         rate of the receiver; spi: its highest clock; i2c: not needed
  --config <file>       project file with [[comm_tolerance]]
  --json                one JSON line instead of text

Options of emi (docs/api/emi.md):
  --probe <node>        measured node, the receiver port of the artificial network
  --detector <list>     comma list of peak, qp, avg (default: all)
  --limit <name|file>   cispr32-a, cispr32-b (mains port), cispr25-5 or an own CSV file:
                        the 10 worst margins and a verdict per detector
  --period <s>          repeat the last period of the run without end; without it qp needs
                        a run of 1 s
  --json <file>         also write levels, margins and verdicts as JSON, a source of
                        'lohuwika report'
  --png <file>          image of the spectrum with the limits

Options of fit (docs/api/fit-parameters.md):
  --library <dir>       part library of the netlist; may repeat
  --measurement <csv>   measurement file, columns with units: time[s],current[A]
  --param <inst>.<param>[=<min>..<max>]
                        parameter to fit; may repeat (default bounds: those of the part)
  --target <probe>=<column>
                        result column, e.g. i(X1.Lw), and its measured column; may repeat
  --weight <column>=<w> factor of the squared error of this column, > 0 (default: 1)
  --max-iter <n>        most iterations (default: 50)
  -o, --output <file>   write the report as JSON
  --write-params <file> write the fitted values as TOML; the file must not exist

Options of fit rational (docs/api/fit-rational.md):
  --order <n>           number of poles, 1 to 100; needs 3 * n points
  -o, --output <file>   write the subcircuit; its name is the file name without ending
  --form laplace|rlc    laplace= sources (default), or R, L and C, with controlled
                        sources only where a value would be negative
  --kind impedance|transfer
                        impedance: two pins p n (default); transfer: four pins
                        outp outn inp inn, volt per volt
  --passive             impedance: change the residues until the real part is not below 0
                        at any checked frequency

Options of mech modal (docs/api/mech.md):
  --modes <n>           number of modes, 1..100 (default 6)
  --config <file>       config file (default: lohuwika-mech.toml next to the board)
  --json <file>         also write the result as JSON
  --png-dir <dir>       one image of the mode shape per mode in <dir>

Options of route (docs/api/route.md):
  --out <file>          output board (default <board>-routed.kicad_pcb; never the input)
  --threads <n>         worker threads (default: all cores; result is the same for any n)
  --grid <mm>           grid cell size, > 0 and <= 1 mm (default 0.1)
  --nets <a,b,...>      route only these nets
  --max-passes <n>      negotiation passes (default 60)
  --json <file>         write the result as JSON
  --progress text|json  progress lines on standard error (default text)
  --resume              continue from <out>.route-state (saved after every pass and on Ctrl+C)
  --config <file>       config with [route] sections (default lohuwika-layout.toml next to the board)
  --via-pullback        post step: move vias off pads (no routing; also for the other post steps)
  --zone-vias           post step: one via per SMD pad of a net with a zone
  --stitch <net>        post step: via stitching of the zones of <net>
  --shield <victim>,<aggressor>  post step: shield vias between two tracks

Exit codes: 0 success, 1 netlist or simulation error, 2 invalid command line,
3 at least one .check failed, a library part outside its limits, or a part rating
exceeded with --ratings strict.
check-project: 0 no problem, 1 at least one problem, 2 invalid command line.
robust: 0 report written (also when faults break checks), 1 netlist error, no
.tran or .check, or baseline fails a check, 2 invalid command line.
layout: 0 run ok (findings are not errors), 1 input or config error, 2 invalid
command line or --compare without baseline, 3 findings with --strict.
report: 0 report written (also with FAIL checks), 1 input error or report not
writable, 2 invalid command line.
library-test: 0 all tests pass, 1 a test fails or the library has errors, 2 invalid
command line.
test: 0 all tests pass (or no tests), 1 project file error or a test with status
error, 2 invalid command line or unknown test, 3 a test failed and none has an error.
comm check: 0 inside the limit or not checked, 1 input error, 2 invalid command line,
3 outside of the limit.
emi: 0 no level above the limit, 1 input or output error, 2 invalid command line or unknown
limit, 3 a level above the limit.
fit: 0 fit done (also when the model is not passive or a parameter not identifiable),
1 input or output error or no convergence, 2 invalid command line.
mech: 0 run ok, 1 input, config or output error, 2 invalid command line.
route: 0 all nets routed, 1 input error, 2 invalid command line, 3 nets unrouted
(routed nets are written), 130 stopped by Ctrl+C (state saved).
";

/// Banner and usage text on `out` (no arguments, `--help`, `-h`).
fn usage(out: &mut dyn Write, version: &str) -> i32 {
    let _ = write!(
        out,
        "LoHuWiKa {version} - transient circuit simulator\n\n{USAGE_TEXT}"
    );
    EXIT_OK
}

/// Stop the running command as Ctrl+C does (LoHuWiKa#124): `report --watch` and `live` end with exit
/// 0, `route` saves its state and ends with exit 130. Without a running command no effect: the
/// next command resets the flag at its start.
pub fn request_stop() {
    interrupt::request();
}

/// Value of the environment variable `new`; if it is not set (or not valid text), the value of
/// `old`, the name before the rename. `None` if neither is set.
pub fn env_with_fallback(new: &str, old: &str) -> Option<String> {
    std::env::var(new).or_else(|_| std::env::var(old)).ok()
}

/// Run the command line tool on `args` (without the program name). Standard output goes to
/// `out`, diagnostics to `err`; returns the exit code. Reads env `LOHUWIKA_TRACE`.
pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let env = env_with_fallback("LOHUWIKA_TRACE", "MSPICE_TRACE"); // alter-name-fallback
    run_with_trace_env(args, env.as_deref(), out, err)
}

/// [`run`] with the value of `LOHUWIKA_TRACE` given by the caller (`None`: not set). An empty
/// value is off; `--trace <dir>` wins over it.
pub fn run_with_trace_env(
    args: &[String],
    trace_env: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let mut trace_dir = trace_env.filter(|d| !d.is_empty()).map(str::to_owned);
    let mut k = 0;
    while let Some(a) = args.get(k) {
        if a == "--trace" {
            match args.get(k + 1) {
                Some(d) if !d.is_empty() => trace_dir = Some(d.clone()),
                _ => return usage_error(err, "option --trace needs a directory"),
            }
            k += 2;
        } else if let Some(d) = a.strip_prefix("--trace=") {
            if d.is_empty() {
                return usage_error(err, "option --trace needs a directory");
            }
            trace_dir = Some(d.to_owned());
            k += 1;
        } else {
            break;
        }
    }
    let args = &args[k..];
    let Some(dir) = trace_dir else {
        return dispatch(args, out, err);
    };
    let trace = trace_cmd::open_trace(&dir, err);
    trace_cmd::traced(&trace, args, out, err, |o, e| dispatch(args, o, e))
}

/// Run one command (global options already removed).
fn dispatch(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let version = lohuwika_core::version::version();
    match args {
        [] => usage(out, version),
        [a] if a == "--help" || a == "-h" => usage(out, version),
        [a] if a == "--version" => {
            let _ = writeln!(out, "LoHuWiKa {version}");
            EXIT_OK
        }
        [a, rest @ ..] if a == "--version" => version_json(rest, out, err),
        [cmd, rest @ ..] if cmd == "run" => run_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "convert" => convert_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "import" => import_cmd::import_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "cache" => cache::command(rest, out, err),
        [cmd, rest @ ..] if cmd == "robust" => robust_cmd::robust_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "live" => live_cmd::live_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "session" => session_cmd::session_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "layout" => layout_cmd::layout_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "mech" => mech_cmd::mech_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "route" => route_cmd::route_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "calc" => calc_cmd::calc_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "comm" => comm_cmd::comm_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "emi" => emi_cmd::emi_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "fit" => fit_cmd::fit_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "trace" => trace_cmd::trace_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "report" => pdf_report::report_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "library-test" => {
            parts_cmd::library_test_command(rest, out, err)
        }
        [cmd, rest @ ..] if cmd == "test" => test_cmd::test_command(rest, out, err),
        [cmd, rest @ ..] if cmd == "check-project" => sidecar::check::check_command(rest, out, err),
        [cmd, ..] => usage_error(err, &format!("unknown command '{cmd}'")),
    }
}

/// `lohuwika --version --json` (LoHuWiKa#020): one JSON line with the version numbers.
/// Any other argument after `--version` is a usage error.
fn version_json(rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    // Only `--json` may follow; else the first argument that is not it.
    let bad = match rest {
        [json] if json == "--json" => None,
        [json, extra, ..] if json == "--json" => Some(extra),
        [other, ..] => Some(other),
        [] => None,
    };
    if let Some(bad) = bad {
        return if bad.starts_with('-') {
            usage_error(err, &format!("unknown option '{bad}'"))
        } else {
            usage_error(err, &format!("unexpected argument '{bad}'"))
        };
    }
    let v = lohuwika_core::version::VersionInfo::current();
    let json = serde_json::json!({
        "name": v.name,
        "version": v.version,
        "api": v.api,
        "protocol": v.protocol,
        "library_format": v.library_format,
    });
    let _ = writeln!(out, "{json}");
    EXIT_OK
}

/// Usage error: message plus a hint, exit code 2.
pub(crate) fn usage_error(err: &mut dyn Write, msg: &str) -> i32 {
    let _ = writeln!(err, "lohuwika: error: {msg}");
    let _ = writeln!(err, "Run 'lohuwika --help' for usage.");
    EXIT_USAGE
}

const THREADS_USAGE: &str = "option --threads needs a positive integer or 'auto'";

/// Value of `--threads`: `Some(None)` for `auto`, `None` for an invalid one.
fn thread_count(value: Option<&String>) -> Option<Option<usize>> {
    let v = value?;
    if v == "auto" {
        return Some(None);
    }
    v.parse::<usize>().ok().filter(|&n| n >= 1).map(Some)
}

/// The `convert` command: binary table to CSV.
fn convert_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let (mut input, mut output, mut threads) = (None, None, None);
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "-o" | "--output" => match rest.next() {
                Some(file) => output = Some(file),
                None => return usage_error(err, &format!("option {a} needs a file name")),
            },
            "--threads" => match thread_count(rest.next()) {
                Some(n) => threads = n,
                None => return usage_error(err, THREADS_USAGE),
            },
            o if o.starts_with('-') => return usage_error(err, &format!("unknown option '{o}'")),
            _ if input.is_some() => return usage_error(err, "more than one table file given"),
            _ => input = Some(a),
        }
    }
    let Some(input) = input else {
        return usage_error(err, "convert needs a table file");
    };
    let Ok((file, length)) = File::open(input).and_then(|f| {
        let length = f.metadata()?.len();
        Ok((f, length))
    }) else {
        let _ = writeln!(err, "lohuwika: error: cannot read '{input}'");
        return EXIT_INPUT;
    };
    if output.is_some_and(|o| outputs::same_file(Path::new(o), Path::new(input))) {
        return usage_error(err, "the CSV file must not be the table file");
    }
    // Checked before the output file is touched: a damaged table leaves it as it was.
    let table = match table_file::AnyTable::open(file, length) {
        Ok(t) => t,
        Err(e) => {
            let _ = writeln!(err, "{input}: error: {e}");
            return EXIT_INPUT;
        }
    };
    match output {
        None => {
            let _ = table.write_csv(threads, out);
        }
        Some(output) => {
            let written = File::create(output).and_then(|mut f| table.write_csv(threads, &mut f));
            if written.is_err() {
                return cannot_write(err, output).code;
            }
        }
    }
    EXIT_OK
}

/// The `run` command.
pub(crate) fn run_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut netlist = String::new();
    let mut output = String::new();
    let mut op_out = String::new();
    let mut fft_out = String::new();
    let mut opt = ImportOptions::default();
    let mut reports: Vec<(report::Format, String)> = Vec::new();
    let mut max_steps = None;
    let mut threads = None;
    let mut threads_given = false;
    let mut format = Format::Csv;
    let mut written = table_file::Output::default();
    let mut digits_given = false;
    let mut save: Vec<String> = Vec::new();
    let mut ac_format: Option<ac_cmd::Format> = None;
    let mut noise_detail = false;
    let mut hb_time = String::new();
    let mut use_cache: Option<bool> = None;
    let mut reuse: Option<String> = None;
    let mut cosim = Cosim::default();
    let mut libraries: Vec<String> = Vec::new();
    let mut show_timing = false;
    let mut jobs = None;
    let mut mc: Option<usize> = None;
    let mut live: Option<live::Target> = None;
    let mut seed: Option<u64> = None;
    let mut wc = false;
    let mut max_ram: Option<Option<u64>> = None;
    let mut record = record_cmd::Record::All;
    let mut window = None;
    let mut format_given = false;
    let mut strict = false;
    let mut ratings = Ratings::Unset;
    let mut report_signals = Vec::new();
    let mut steady = steady_cmd::Steady::default();
    let mut shoot = shoot_cmd::Shoot::default();
    let mut periods = period_cmd::PeriodCache::default();
    let mut progress = progress::Options::default();
    let mut k = 0;
    while k < args.len() {
        let a = args[k].as_str();
        if a == "-o" || a == "--output" {
            k += 1;
            match args.get(k) {
                Some(file) => output = file.clone(),
                None => return usage_error(err, &format!("option {a} needs a file name")),
            }
        } else if a == "--report-signals" {
            k += 1;
            let names = args.get(k).map(|v| html_report::split(v));
            match names.filter(|n| !n.is_empty()) {
                Some(names) => report_signals = names,
                None => {
                    return usage_error(
                        err,
                        "option --report-signals needs signals like v(out),i(R1)",
                    )
                }
            }
        } else if a == "--report" {
            let (Some(format), Some(path)) = (args.get(k + 1), args.get(k + 2)) else {
                return usage_error(err, "option --report needs a format and a file name");
            };
            let Some(format) = report::Format::parse(format) else {
                return report::usage_code(
                    err,
                    "E1010",
                    &format!("unknown report format '{format}'; known: json, junit, html"),
                );
            };
            if reports.iter().any(|(_, p)| p == path) {
                return report::usage_code(
                    err,
                    "E1014",
                    &format!("--report path {path} given twice"),
                );
            }
            reports.push((format, path.clone()));
            k += 2;
        } else if a == "--op-out" {
            k += 1;
            match args.get(k) {
                Some(file) => op_out = file.clone(),
                None => return usage_error(err, "option --op-out needs a file name"),
            }
        } else if a == "--hb-time" {
            k += 1;
            match args.get(k) {
                Some(file) => hb_time = file.clone(),
                None => return usage_error(err, "option --hb-time needs a file name"),
            }
        } else if a == "--fft-out" {
            k += 1;
            match args.get(k) {
                Some(file) => fft_out = file.clone(),
                None => return usage_error(err, "option --fft-out needs a file name"),
            }
        } else if a == "--cosim" || a == "--events" {
            k += 1;
            let Some(file) = args.get(k) else {
                return usage_error(err, &format!("option {a} needs a file name"));
            };
            if a == "--cosim" {
                cosim.config = file.clone();
            } else {
                cosim.events = file.clone();
            }
        } else if a == "--power" {
            k += 1;
            match args.get(k) {
                Some(file) => cosim.power = file.clone(),
                None => return usage_error(err, "option --power needs a file name"),
            }
        } else if a == "--library" {
            k += 1;
            match args.get(k) {
                Some(dir) => libraries.push(dir.clone()),
                None => return usage_error(err, "option --library needs a directory"),
            }
        } else if a == "--threads" {
            k += 1;
            threads = match thread_count(args.get(k)) {
                Some(n) => n,
                None => return usage_error(err, THREADS_USAGE),
            };
            threads_given = true;
        } else if a == "--cache" {
            // `--no-cache` wins in any order (R1).
            use_cache = Some(use_cache != Some(false));
        } else if a == "--no-cache" {
            use_cache = Some(false);
        } else if a == "--reuse" {
            k += 1;
            match args.get(k).filter(|f| !f.is_empty() && !f.starts_with('-')) {
                Some(f) => reuse = Some(f.clone()),
                None => return usage_error(err, "option --reuse needs a result file"),
            }
        } else if a == "--digits" {
            k += 1;
            match args.get(k).and_then(|v| v.parse::<u32>().ok()) {
                Some(n) if (6..=17).contains(&n) => {
                    written.digits = n;
                    digits_given = true;
                }
                _ => return usage_error(err, "option --digits needs a number from 6 to 17"),
            }
        } else if a == "--thin" {
            k += 1;
            match args
                .get(k)
                .and_then(|v| lohuwika_spice::expr::parse_spice_number(v))
            {
                Some(e) if e > 0.0 && e < 1.0 => written.thin = Some(e),
                _ => {
                    return usage_error(
                        err,
                        "option --thin needs a relative error above 0 and below 1",
                    )
                }
            }
        } else if a == "--save" {
            k += 1;
            let Some(list) = args.get(k).filter(|l| !l.trim().is_empty()) else {
                return usage_error(err, "option --save needs a list such as v(out),i(l1)");
            };
            save.extend(
                list.split(',')
                    .map(|n| n.trim().to_ascii_lowercase())
                    .filter(|n| !n.is_empty()),
            );
        } else if a == "--record" {
            k += 1;
            record = match args.get(k).and_then(|v| record_cmd::Record::parse(v)) {
                Some(record_cmd::Record::PrePost(0, 0)) => {
                    return report::usage_code(err, "E1076", record_cmd::NO_ROWS)
                }
                Some(r) => r,
                None => {
                    return usage_error(
                        err,
                        "option --record needs all, none, checks, on-fail or pre-post=<x>,<y>",
                    )
                }
            };
        } else if a == "--window" {
            k += 1;
            window = match record_cmd::window(args.get(k)) {
                Some(w) => Some(w),
                None => {
                    let (code, text) = record_cmd::BAD_WINDOW;
                    return report::usage_code(err, code, text);
                }
            };
        } else if a == "--ratings" {
            k += 1;
            ratings = match args.get(k).and_then(|v| Ratings::parse(v)) {
                Some(r) => r,
                None => return usage_error(err, "option --ratings needs warn, strict or off"),
            };
        } else if a == "--format" {
            format_given = true;
            k += 1;
            format = match args.get(k).and_then(|v| Format::parse(v)) {
                Some(f) => f,
                None => return usage_error(err, "option --format needs csv or bin"),
            };
        } else if a == "--ac-format" {
            k += 1;
            ac_format = args.get(k).and_then(|v| ac_cmd::Format::parse(v));
            if ac_format.is_none() {
                let (code, text) = ac_cmd::BAD_FORMAT;
                return report::usage_code(err, code, text);
            }
        } else if a == "--noise-detail" {
            noise_detail = true;
        } else if a == "--strict" {
            strict = true;
        } else if a == "--timing" {
            show_timing = true;
        } else if a == "--max-ram" {
            k += 1;
            match args.get(k).and_then(|v| ram::parse(v)) {
                Some(m) => max_ram = Some(m),
                None => return report::usage_code(err, ram::CODE, ram::USAGE),
            }
        } else if a == "--jobs" {
            k += 1;
            match args.get(k).and_then(|v| v.parse::<usize>().ok()) {
                Some(n) if n >= 1 => jobs = Some(n),
                _ => return report::usage_code(err, "E1052", "--jobs needs 1 or more"),
            }
        } else if a == "--mc" {
            k += 1;
            match args.get(k).and_then(|v| v.parse::<usize>().ok()) {
                Some(n) if (1..=lohuwika_spice::netlist::MAX_MC_RUNS).contains(&n) => mc = Some(n),
                _ => return report::usage_code(err, "E1061", "--mc needs 1 to 100000 runs"),
            }
        } else if a == "--live" {
            k += 1;
            match live::Target::parse(args.get(k), err) {
                Ok(t) => live = Some(t),
                Err(code) => return code,
            }
        } else if a == "--seed" {
            k += 1;
            match args.get(k).and_then(|v| v.parse::<u64>().ok()) {
                Some(n) => seed = Some(n),
                None => return usage_error(err, "--seed needs a whole number from 0 to 2^64 - 1"),
            }
        } else if a == "--wc" {
            wc = true;
        } else if a == "--fixed-step" {
            opt.adaptive = false;
        } else if a == "--fast" || a.starts_with("--fast=") {
            opt.fast = match a.strip_prefix("--fast=").unwrap_or("2") {
                "1" => Some(1),
                "2" => Some(2),
                "3" => Some(3),
                _ => return usage_error(err, "option --fast needs 1, 2 or 3"),
            };
        } else if a == "--temp" {
            k += 1;
            let celsius = args
                .get(k)
                .and_then(|v| lohuwika_spice::expr::parse_spice_number(v))
                .filter(|v| v.is_finite());
            let Some(celsius) = celsius else {
                return usage_error(err, "option --temp needs a temperature in degC");
            };
            if let Some(text) = temperature_problem(celsius) {
                return report::usage_code(err, "E0510", &text);
            }
            opt.temperature = Some(celsius);
        } else if a == "--max-step" {
            k += 1;
            let seconds = args
                .get(k)
                .and_then(|v| lohuwika_spice::expr::parse_spice_number(v));
            match seconds {
                Some(v) if v > 0.0 && v.is_finite() => opt.max_step = Some(v),
                _ => return usage_error(err, "option --max-step needs a positive time in seconds"),
            }
        } else if a == "--max-steps" {
            k += 1;
            let Some(v) = args.get(k) else {
                return usage_error(err, "option --max-steps needs a value");
            };
            match v.parse::<u64>() {
                Ok(n) if n >= 1 => max_steps = Some(n),
                _ => {
                    return usage_error(
                        err,
                        &format!("--max-steps must be a whole number > 0, got '{v}'"),
                    )
                }
            }
        } else if let Some(taken) = steady.option(a, args.get(k + 1)) {
            match taken {
                Ok(value) => k += usize::from(value),
                Err(wrong) => return wrong.print(err),
            }
        } else if let Some(taken) = shoot.option(a, args.get(k + 1)) {
            match taken {
                Ok(()) => k += 1,
                Err(wrong) => return wrong.print(err),
            }
        } else if let Some(taken) = periods.option(a, args.get(k + 1), err) {
            match taken {
                Ok(value) => k += usize::from(value),
                Err(code) => return code,
            }
        } else if let Some(taken) = progress.option(a, args.get(k + 1), err) {
            match taken {
                Ok(value) => k += usize::from(value),
                Err(code) => return code,
            }
        } else if a.starts_with('-') {
            return usage_error(err, &format!("unknown option '{a}'"));
        } else if netlist.is_empty() {
            netlist = a.to_owned();
        } else {
            return usage_error(err, "more than one netlist given");
        }
        k += 1;
    }
    if netlist.is_empty() {
        return usage_error(err, "run needs a netlist file");
    }
    // LoHuWiKa#335: the netlist of a project file with its devices, sweep and tolerance.
    if sidecar::is_project(&netlist) {
        let a = sidecar::RunArgs {
            args,
            project: &netlist,
            libraries: &libraries,
            mc: mc.is_some(),
            seed: seed.is_some(),
            wc,
        };
        return sidecar::run_project(&a, out, err);
    }
    let pattern = match steady.settings() {
        Ok(s) => s,
        Err(wrong) => return wrong.print(err),
    };
    let stops = pattern.as_ref().is_some_and(|p| p.stop_after.is_some());
    let other = [
        (stops, "--steady-stop"),
        (shoot.given(), "--shoot"),
        // The file has no place for the comment line.
        (format == Format::Binary, "--format bin"),
        (!opt.adaptive, "--fixed-step"),
    ];
    let period_cache = match periods.settings(steady.given(), &other, err) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let shooting = match shoot.settings() {
        Ok(s) => s,
        Err(wrong) => return wrong.print(err),
    };
    if let Err(text) = progress.check() {
        return usage_error(err, text);
    }
    if steady.given() {
        // Other loops, or no run at all.
        let given = [
            (!cosim.config.is_empty(), "--cosim"),
            (!cosim.power.is_empty(), "--power"),
            (reuse.is_some(), "--reuse"),
        ];
        if let Some(option) = record_cmd::conflict(&given) {
            return usage_error(err, &format!("--steady cannot be used with {option}"));
        }
    }
    if shoot.given() {
        if shoot.auto() && !steady.given() {
            let (code, text) = shoot_cmd::NO_PROBE;
            let _ = writeln!(err, "{netlist}: error[{code}]: {text}");
            return EXIT_INPUT;
        }
        let given = [
            (steady.given() && !shoot.auto(), "--steady"),
            (!cosim.config.is_empty(), "--cosim"),
            (!cosim.power.is_empty(), "--power"),
            (reuse.is_some(), "--reuse"),
            // The file has no place for the comment line.
            (format == Format::Binary, "--format bin"),
        ];
        if let Some(option) = record_cmd::conflict(&given) {
            return usage_error(err, &format!("--shoot cannot be used with {option}"));
        }
    }
    let record_none = record == record_cmd::Record::None;
    if record_none {
        // LoHuWiKa#196: no waveform, so no file and nothing that needs the rows.
        if !output.is_empty() {
            return report::usage_code(err, "E1074", record_cmd::NO_FILE);
        }
        let given = [
            (!save.is_empty(), "--save"),
            (format_given, "--format"),
            (digits_given, "--digits"),
            (written.thin.is_some(), "--thin"),
            (window.is_some(), "--window"),
            (!op_out.is_empty(), "--op-out"),
            (!fft_out.is_empty(), "--fft-out"),
            (!hb_time.is_empty(), "--hb-time"),
            (!cosim.config.is_empty(), "--cosim"),
            (!cosim.events.is_empty(), "--events"),
            (!cosim.power.is_empty(), "--power"),
            (reuse.is_some(), "--reuse"),
        ];
        if let Some(option) = record_cmd::conflict(&given) {
            return usage_error(err, &format!("{option} cannot be used with --record none"));
        }
    }
    if record == record_cmd::Record::Checks && !save.is_empty() {
        return usage_error(err, "--save cannot be used with --record checks");
    }
    let pre_post = matches!(record, record_cmd::Record::PrePost(..));
    if pre_post && window.is_some() {
        return usage_error(err, "--window cannot be used with --record pre-post");
    }
    let choice = record_cmd::Choice { record, window };
    let html = reports.iter().any(|(f, _)| *f == report::Format::Html);
    if !report_signals.is_empty() && !html {
        return usage_error(err, "option --report-signals needs --report html");
    }
    if opt.fast.is_some() && !opt.adaptive {
        return usage_error(err, "--fast cannot be used with --fixed-step");
    }
    if !cosim.events.is_empty() && cosim.config.is_empty() {
        return usage_error(err, "option --events needs --cosim");
    }
    if format == Format::Binary && (output.is_empty() || !cosim.config.is_empty()) {
        return usage_error(err, "option --format bin needs -o and excludes --cosim");
    }
    if digits_given && format != Format::Binary {
        return usage_error(err, "option --digits needs --format bin");
    }
    written.format = format;
    // LoHuWiKa#062, #063: options a run of many runs cannot use.
    let other = [
        (!cosim.config.is_empty(), "--cosim"),
        (!cosim.power.is_empty(), "--power"),
        (reuse.is_some(), "--reuse"),
        (use_cache == Some(true), "--cache"),
        (digits_given, "--digits"),
        (!op_out.is_empty(), "--op-out"),
        (!fft_out.is_empty(), "--fft-out"),
        (!hb_time.is_empty(), "--hb-time"),
        (!reports.is_empty(), "--report"),
        (written.thin.is_some(), "--thin"),
        (steady.given(), "--steady"),
        (shoot.given(), "--shoot"),
        (progress.on(), "--progress"),
        // LoHuWiKa#367: before, they did nothing.
        (ac_format.is_some(), "--ac-format"),
        (noise_detail, "--noise-detail"),
        (strict, "--strict"),
    ];
    let conflict = record_cmd::conflict(&other);
    if mc.is_some() && wc {
        return report::usage_code(err, "E1060", "choose --mc or --wc");
    }
    if seed.is_some() && mc.is_none() {
        return usage_error(err, "--seed needs --mc");
    }
    if live.is_some() && wc {
        return live::needs_runs(err);
    }
    // LoHuWiKa#271: before anything is read twice or written.
    let live_file = match &live {
        Some(live::Target::File(path)) => path.as_str(),
        _ => "",
    };
    let mut files = outputs::Files::default()
        .output("--live", live_file)
        .output("--op-out", &op_out)
        .output("--hb-time", &hb_time)
        .output("--events", &cosim.events)
        .spectra(&fft_out, &netlist);
    for (_, path) in &reports {
        files = files.output("--report", path);
    }
    let ending = if format == Format::Binary {
        "bin"
    } else {
        "csv"
    };
    let files = files
        .input("the file of --reuse", reuse.as_deref().unwrap_or_default())
        .input("the file of --cosim", &cosim.config)
        .input("the file of --power", &cosim.power)
        .input("the netlist", &netlist)
        .waveform(&output, ending)
        .netlist(&netlist, &libraries);
    if let Some(text) = files.clash() {
        return usage_error(err, &text);
    }
    // LoHuWiKa#194: `--max-ram` > project file > auto; one budget for all runs of the process.
    let step_ram = || {
        max_ram
            .or_else(|| cache::read_sidecar(&netlist).ok().and_then(|s| s.max_ram))
            .flatten()
    };
    let runs = |vary| step_cmd::Runs {
        netlist: &netlist,
        vary,
        opt: &opt,
        max_steps,
        libraries: &libraries,
        save: &save,
        output: &output,
        format,
        choice,
        ratings,
        jobs,
        threads,
        max_ram: step_ram(),
        timing: show_timing,
        reuse: step_cmd::Reuse::default(),
        cancel: None,
    };
    if mc.is_some() || wc {
        let what = if wc { "--wc" } else { "--mc" };
        if let Some(option) = conflict {
            return usage_error(err, &format!("{option} cannot be used with {what}"));
        }
        let deck = boards::read(&netlist);
        if !matches!(lohuwika_spice::netlist::step_sweep(&deck), Ok(None)) {
            return usage_error(err, &format!("{what} cannot be used with .step"));
        }
        let flat = opt.flatten(&deck, !libraries.is_empty(), &[]);
        if flat.directives.iter().any(|d| d.name == ".fft") {
            fft_cmd::not_with(what, err);
        }
        boards::print_notices(&flat.board.notices, err);
        // LoHuWiKa#336: parameters of part instances are checked with the library.
        let parts =
            if !libraries.is_empty() && lohuwika_spice::netlist::tolerates_part_parameters(&flat) {
                match parts_cmd::load(&libraries, err) {
                    Ok(l) => Some(l),
                    Err(failed) => return failed.code,
                }
            } else {
                None
            };
        let tol = match lohuwika_spice::netlist::tolerances_with_parts(&flat, parts.as_ref()) {
            Ok(t) => t,
            Err(e) => return step_refused(&e, err),
        };
        let method = match mc {
            Some(n) => step_cmd::Method::MonteCarlo(
                n,
                seed.unwrap_or_else(|| {
                    let s = step_cmd::new_seed();
                    let _ = writeln!(err, "notice: seed {s}");
                    s
                }),
            ),
            None => step_cmd::Method::WorstCase,
        };
        let vary = step_cmd::Vary::Elements {
            flat: &flat,
            tol: &tol,
            method,
        };
        if let Err(f) = comm_cmd::of_netlist(&netlist, err) {
            return comm_failed(&f, err).code;
        }
        return step_cmd::run(&runs(vary), live.as_ref(), out, err).code;
    }
    // LoHuWiKa#062: `.step` in the netlist file. Only files that name it are read twice.
    // LoHuWiKa#335: or in the lines of the project file of `lohuwika run <project>`.
    let in_project = lohuwika_spice::netlist::project_lines(&netlist)
        .is_some_and(|p| p.lines.iter().any(|l| l.text.starts_with(".step")));
    let stepped = std::fs::read(&netlist)
        .ok()
        .filter(|t| in_project || t.windows(5).any(|w| w.eq_ignore_ascii_case(b".step")))
        .map(|_| boards::read(&netlist));
    if let Some(deck) = stepped {
        let sweep = match lohuwika_spice::netlist::step_sweep(&deck) {
            Ok(s) => s,
            Err(e) => return step_refused(&e, err),
        };
        if let Some(sweep) = sweep {
            if let Some(option) = conflict {
                return usage_error(err, &format!("{option} cannot be used with .step"));
            }
            if let Some((loc, text)) = step_cmd::unknown_parameter(&deck, &sweep) {
                return step_cmd::refused(err, "E1051", &loc.file, loc.line, &text).code;
            }
            let word =
                |l: &lohuwika_spice::lexer::Line| l.text.split_whitespace().next() == Some(".fft");
            if deck.lines.iter().any(word) {
                fft_cmd::not_with(".step", err);
            }
            let vary = step_cmd::Vary::Params {
                deck: &deck,
                sweep: &sweep,
            };
            if let Err(f) = comm_cmd::of_netlist(&netlist, err) {
                return comm_failed(&f, err).code;
            }
            boards::step_notices(&deck, err);
            return step_cmd::run(&runs(vary), live.as_ref(), out, err).code;
        }
    }
    if live.is_some() {
        return live::needs_runs(err);
    }
    if pre_post {
        return usage_error(err, "--record pre-post needs --mc, --wc or .step");
    }
    let started = Instant::now();
    let mut timing = timing::Timing::default();
    let mut mode = FastMode::default();
    let mut page = html_report::Page::default();
    if html {
        page.wanted = Some(report_signals);
        page.libraries.clone_from(&libraries);
    }
    let shared = progress::Shared::new(err);
    let mut err = &shared;
    let mut meter = progress.meter(&shared, started);
    let mut tee = html_report::Tee::new(&mut err, page.wanted.is_some());
    let comm = comm_cmd::of_netlist(&netlist, &mut tee);
    let failed = comm.as_ref().err().map(|f| comm_failed(f, &mut tee));
    let run = failed.unwrap_or_else(|| {
        simulate(
            &netlist,
            &output,
            &op_out,
            &opt,
            max_steps,
            threads,
            &Written {
                output: written,
                save,
                ac_format,
                noise_detail,
                hb_time,
                cache: use_cache,
                reuse,
                threads: threads_given,
                max_ram,
                choice,
                ratings,
                strict,
                fft_out,
                steady: pattern,
                period_cache,
                shoot: shooting,
                shoot_auto: shoot.auto(),
            },
            &cosim,
            &libraries,
            &mut timing,
            &mut mode,
            &mut page,
            meter.as_mut(),
            out,
            &mut tee,
        )
    });
    page.messages(&tee.text);
    if show_timing {
        timing.write(started.elapsed(), &mut err);
    }
    let mut error = run.errors.first().cloned();
    let end = |code, error: Option<(String, String)>| {
        if let Some(m) = meter {
            m.done(code, error.as_ref());
        }
        code
    };
    // A command line error (E1015) writes no report.
    if reports.is_empty() || page.refused {
        return end(run.code, error);
    }
    let mut doc = report::Report::new(&netlist, &run, mode, started.elapsed());
    doc.comm = comm.unwrap_or_default();
    let mut code = run.code;
    for (format, path) in &reports {
        if let Err(e) = report::write(&doc, &page, *format, path) {
            let text = format!("cannot write report {path}: {e}");
            let _ = writeln!(err, "lohuwika: error E1011: {text}");
            if code != EXIT_INPUT {
                error = Some(("E1011".to_owned(), text));
            }
            code = EXIT_INPUT;
        }
    }
    end(code, error)
}

/// Fast mode of one `run` (LoHuWiKa#164): level asked for and level of the result.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct FastMode {
    /// From `--fast` or `.options fast`; `None`: normal mode.
    pub asked: Option<u8>,
    /// Level of the result: lower after a Newton failure, `None` on the general solver.
    pub used: Option<u8>,
}

impl FastMode {
    /// The run ended at level `used` (`None`: normal mode); a notice when it is another one than
    /// asked for (LoHuWiKa#164).
    pub(crate) fn ran(&mut self, used: Option<u8>, fallback: Option<&str>, err: &mut dyn Write) {
        if self.asked.is_none() || used == self.used {
            return;
        }
        self.used = used;
        let _ = match (used, fallback) {
            (Some(level), _) => writeln!(
                err,
                "notice: fast mode: Newton iteration failed, result computed at level {level}"
            ),
            (None, None) => writeln!(
                err,
                "notice: fast mode off: Newton iteration failed at every level, result computed \
                 in normal mode"
            ),
            (None, Some(why)) => writeln!(
                err,
                "notice: fast mode off: the general solver ({why}) has no guard against \
                 drifting oscillations, result computed in normal mode"
            ),
        };
    }
}

/// Outcome of one `run`: exit code, measurements, errors with their codes (report files).
pub(crate) struct RunOutcome {
    pub code: i32,
    pub outcomes: Vec<lohuwika_spice::measure::Outcome>,
    pub errors: Vec<(String, String)>,
    /// Time and energy per power state (LoHuWiKa#106).
    pub power: Vec<lohuwika_spice::parts::power::StateUse>,
    /// Violated limits of library parts (LoHuWiKa#177); `None`: not checked.
    pub limits: Option<Vec<lohuwika_spice::parts::LimitViolation>>,
}

impl RunOutcome {
    /// Run stopped before any measurement: exit code [`EXIT_INPUT`] with `errors`.
    fn failed(errors: Vec<(String, String)>) -> Self {
        Self {
            code: EXIT_INPUT,
            outcomes: Vec::new(),
            errors,
            power: Vec::new(),
            limits: None,
        }
    }

    fn error(code: &str, message: String) -> Self {
        Self::failed(vec![(code.to_owned(), message)])
    }

    /// Wrong options, found after the netlist was read: [`usage_error`].
    fn usage(err: &mut dyn Write, text: String) -> Self {
        Self {
            code: usage_error(err, &text),
            ..Self::error(report::INPUT, text)
        }
    }

    /// As [`RunOutcome::usage`], with an error code.
    fn usage_code(err: &mut dyn Write, code: &str, text: &str) -> Self {
        Self {
            code: report::usage_code(err, code, text),
            ..Self::error(code, text.to_owned())
        }
    }

    /// Nothing to report: exit code [`EXIT_OK`].
    fn good() -> Self {
        Self {
            code: EXIT_OK,
            ..Self::failed(Vec::new())
        }
    }
}

/// Print the error of a `.step` or `.tol` line; the exit code.
fn step_refused(e: &lohuwika_spice::netlist::StepError, err: &mut dyn Write) -> i32 {
    step_cmd::refused(err, e.code, &e.loc.file, e.loc.line, &e.message).code
}

/// Error in `[[comm_tolerance]]` of the project file (LoHuWiKa#041).
fn comm_failed(f: &pdf_report::Failure, err: &mut dyn Write) -> RunOutcome {
    let mut errors = Vec::new();
    for l in &f.lines {
        let _ = writeln!(err, "{l}");
        let text = l.strip_prefix("error ").unwrap_or(l);
        let (code, text) = text.split_once(": ").unwrap_or((report::INPUT, text));
        errors.push((code.to_owned(), text.to_owned()));
    }
    RunOutcome::failed(errors)
}

/// Error of a CSV file (`-o`, `--op-out`) that cannot be written.
fn cannot_write(err: &mut dyn Write, path: &str) -> RunOutcome {
    let _ = writeln!(err, "lohuwika: error: cannot write '{path}'");
    RunOutcome::error(report::RUN, format!("cannot write '{path}'"))
}

/// `--cosim` and `--events` of `run` (LoHuWiKa#057); empty: not given.
#[derive(Default)]
pub(crate) struct Cosim {
    config: String,
    events: String,
    /// `--power` (LoHuWiKa#106).
    pub power: String,
}

/// What `run -o` writes and `--save` (LoHuWiKa#165).
struct Written {
    output: table_file::Output,
    /// `--save`, lower case; empty: the `.save` lines of the netlist, or all columns.
    save: Vec<String>,
    /// `--ac-format`.
    ac_format: Option<ac_cmd::Format>,
    /// `--noise-detail`.
    noise_detail: bool,
    /// `--hb-time` (LoHuWiKa#083); empty: not given.
    hb_time: String,
    /// `--cache` (`Some(true)`), `--no-cache` (`Some(false)`) (LoHuWiKa#166).
    cache: Option<bool>,
    /// `--reuse <file.bin>` (LoHuWiKa#166).
    reuse: Option<String>,
    /// `--threads` was given: it wins over `threads` of the project file (LoHuWiKa#008).
    threads: bool,
    /// `--max-ram` (LoHuWiKa#194): `Some(None)` for `auto`; wins over the project file.
    max_ram: Option<Option<u64>>,
    /// `--record` and `--window`.
    choice: record_cmd::Choice,
    /// `--ratings` (LoHuWiKa#070).
    ratings: Ratings,
    /// `--strict` (LoHuWiKa#041).
    strict: bool,
    /// `--fft-out` (LoHuWiKa#060); empty: not given.
    fft_out: String,
    /// `--steady` and its options (LoHuWiKa#018).
    steady: Option<PatternSettings>,
    /// `--period-cache` and its options (LoHuWiKa#031).
    period_cache: Option<PeriodCacheSettings>,
    /// `--shoot` and its options (LoHuWiKa#030).
    shoot: Option<ShootSettings>,
    /// `--shoot auto` (LoHuWiKa#173): the period comes from the pattern of `steady`.
    shoot_auto: bool,
}

/// Columns of `--save` (or else `.save`) in the result table, time first and then in table
/// order; `None`: all. Error: report code and text of an unknown signal.
pub(crate) fn save_columns(
    nodes: &[String],
    currents: &[String],
    simulation: &lohuwika_spice::import::Simulation,
    cli: &[String],
) -> Result<Option<Vec<usize>>, (String, String)> {
    let wanted: Vec<(String, Option<&lohuwika_spice::netlist::SourceLoc>)> = if cli.is_empty() {
        simulation
            .save
            .iter()
            .map(|(n, l)| (n.clone(), Some(l)))
            .collect()
    } else {
        cli.iter().map(|n| (n.clone(), None)).collect()
    };
    if wanted.is_empty() {
        return Ok(None);
    }
    let head = csv::header(nodes, currents).to_ascii_lowercase();
    let names: Vec<&str> = head.trim_end().split(',').collect();
    let mut keep = vec![0];
    for (name, loc) in &wanted {
        let Some(k) = names.iter().position(|n| n == name) else {
            let text = match loc {
                Some(loc) => lohuwika_spice::import::Diagnostic::new(
                    loc,
                    format!(".save: unknown signal '{name}'"),
                )
                .format(),
                None => format!("lohuwika: error: --save: unknown signal '{name}'"),
            };
            return Err((report::INPUT.to_owned(), text));
        };
        keep.push(k);
    }
    keep.sort_unstable();
    keep.dedup();
    Ok(Some(keep))
}

/// Error of a simulation that stopped: `<netlist>: error: simulation failed: <message>`, or
/// `<netlist>: error[E0234]: <message>`.
pub(crate) fn simulation_failed(
    err: &mut dyn Write,
    netlist: &str,
    e: &lohuwika_core::Error,
) -> RunOutcome {
    // A state machine that finds no stable state (LoHuWiKa#229), shooting (LoHuWiKa#030).
    let known = |code: &str| code == "E0234" || code.starts_with("E036");
    let coded = e.message().split_once(": ");
    if let Some((code, text)) = coded.filter(|(code, _)| known(code)) {
        let _ = writeln!(err, "{netlist}: error[{code}]: {text}");
        return RunOutcome::error(code, text.to_owned());
    }
    let text = format!("simulation failed: {}", e.message());
    let _ = writeln!(err, "{netlist}: error: {text}");
    RunOutcome::error(report::RUN, text)
}

/// Print the engine warnings (one per line of `warnings`) as `<prefix>warning: <text>`.
pub(crate) fn print_warnings(err: &mut dyn Write, prefix: &str, warnings: &str) {
    for w in warnings.lines() {
        let _ = writeln!(err, "{prefix}warning: {w}");
    }
}

/// Print what does not follow a temperature other than 27 degC (LoHuWiKa#218).
pub(crate) fn temperature_notices(
    simulation: &lohuwika_spice::import::Simulation,
    err: &mut dyn Write,
) {
    for n in &simulation.temperature_notices {
        let _ = writeln!(err, "{}", n.format_with("notice"));
    }
}

/// Print the notices of a run (LoHuWiKa#099) as `<prefix>notice: <text>`.
pub(crate) fn print_notices(err: &mut dyn Write, prefix: &str, notices: &[String]) {
    for n in notices {
        let _ = writeln!(err, "{prefix}notice: {n}");
    }
}

/// The simulation of a flat netlist, with the parts of `library` if given; its errors to `err`.
pub(crate) fn import(
    flat: &lohuwika_spice::netlist::FlatNetlist,
    library: Option<&lohuwika_spice::parts::PartLibrary>,
    opt: &ImportOptions,
    err: &mut dyn Write,
) -> Result<lohuwika_spice::import::Simulation, RunOutcome> {
    if let Some(library) = library {
        return parts_cmd::from_flat(flat, library, opt, err);
    }
    build_simulation(flat, opt).map_err(|e| {
        let mut errors = Vec::new();
        for d in e.diagnostics() {
            let _ = writeln!(err, "{}", d.format());
            errors.push(report::diagnostic(d));
        }
        RunOutcome::failed(errors)
    })
}

/// Make the pin currents `i(<instance>.<pin>)` in `signals` result columns (LoHuWiKa#219).
/// The error goes to `err`; other unknown signals are found later.
pub(crate) fn add_pin_currents(
    simulation: &mut lohuwika_spice::import::Simulation,
    signals: &[String],
    err: &mut dyn Write,
) -> Result<(), RunOutcome> {
    for s in signals {
        if let Err(e) = simulation.add_pin_current(s) {
            let _ = writeln!(err, "lohuwika: error {e}");
            return Err(RunOutcome::error(e.code, e.message));
        }
    }
    Ok(())
}

/// `--reuse` of a run that is never stored.
fn reuse_refused(err: &mut dyn Write) -> RunOutcome {
    let text = "--reuse needs a .tran analysis and excludes --cosim and --power";
    let _ = writeln!(err, "lohuwika: error: {text}");
    RunOutcome::error(report::INPUT, text.to_owned())
}

/// Read, import and simulate `netlist`; CSV to `out` or `output`, table to `err`.
#[allow(clippy::too_many_arguments)]
fn simulate(
    netlist: &str,
    output: &str,
    op_out: &str,
    opt: &ImportOptions,
    max_steps: Option<u64>,
    threads: Option<usize>,
    written: &Written,
    cosim: &Cosim,
    libraries: &[String],
    timing: &mut timing::Timing,
    mode: &mut FastMode,
    page: &mut html_report::Page,
    mut progress: Option<&mut progress::Meter<'_>>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> RunOutcome {
    if File::open(netlist).is_err() {
        let _ = writeln!(err, "lohuwika: error: cannot read '{netlist}'");
        return RunOutcome::error(report::INPUT, format!("cannot read '{netlist}'"));
    }
    let _ = take_file_read_time();
    let begin = Instant::now();
    let built = if libraries.is_empty() {
        let flat = opt.flatten(&boards::read(netlist), false, &[]);
        import(&flat, None, opt, err)
    } else {
        parts_cmd::build(netlist, libraries, opt, err)
    };
    timing.read = take_file_read_time();
    timing.parse = begin.elapsed().saturating_sub(timing.read);
    let mut simulation = match built {
        Ok(s) => s,
        Err(failed) => return failed,
    };
    let shown = page.wanted.clone().unwrap_or_default();
    for signals in [&written.save, &shown] {
        if let Err(failed) = add_pin_currents(&mut simulation, signals, err) {
            return failed;
        }
    }
    simulation.settings.max_steps = max_steps;
    simulation.settings.pattern.clone_from(&written.steady);
    let period_cache = &mut simulation.settings.period_cache;
    period_cache.clone_from(&written.period_cache);
    simulation.settings.shoot.clone_from(&written.shoot);
    if let Some(p) = &mut progress {
        let stop = simulation.transient.then_some(simulation.settings.stop);
        let shown = written.steady.as_ref().filter(|_| !written.shoot_auto);
        let probe = shown.map(|s| s.probe.as_deref());
        p.start(&simulation.circuit, stop, probe);
    }
    if let Some(p) = &mut simulation.settings.pattern {
        // Rows before the start time are not written (LoHuWiKa#273).
        p.stop_from = simulation.start;
    }
    for w in &simulation.warnings {
        let _ = writeln!(err, "{}", w.format_with("warning"));
    }
    for n in &simulation.notices {
        let _ = writeln!(err, "{}", n.format_with("notice"));
    }
    temperature_notices(&simulation, err);
    if !written.fft_out.is_empty() && simulation.ffts.is_empty() {
        let (code, text) = fft_cmd::NO_FFT;
        return RunOutcome::usage_code(err, code, text);
    }
    if let Err((code, text)) = written.choice.fits(&simulation) {
        return RunOutcome::usage_code(err, code, text);
    }
    if simulation.dc.is_some() {
        let options = &written.output;
        let binary = options.format == Format::Binary;
        if binary || options.thin.is_some() {
            let option = if binary { "--format bin" } else { "--thin" };
            let text = format!("{option} cannot be used with .dc");
            return RunOutcome::usage(err, text);
        }
    }
    let ac_text = match &simulation.ac {
        None if written.ac_format.is_some() => Some("--ac-format needs a .ac analysis".to_owned()),
        None => None,
        Some(ac) if ac.probe.is_some() && !written.save.is_empty() => {
            Some("--save cannot be used with .loop".to_owned())
        }
        Some(_) => ac_cmd::conflict(&written.output, written.choice)
            .map(|option| format!("{option} cannot be used with .ac")),
    };
    let noise_text = match &simulation.noise {
        None if written.noise_detail => Some("--noise-detail needs a .noise analysis".to_owned()),
        None => None,
        Some(_) => noise_cmd::conflict(&written.output, written.choice, &written.save)
            .map(|option| format!("{option} cannot be used with .noise")),
    };
    let pz_text = simulation.pz.as_ref().and_then(|_| {
        noise_cmd::conflict(&written.output, written.choice, &written.save)
            .map(|option| format!("{option} cannot be used with .pz"))
    });
    let hb_text = match &simulation.hb {
        None if !written.hb_time.is_empty() => Some("--hb-time needs a .hb analysis".to_owned()),
        None => None,
        Some(_) => ac_cmd::conflict(&written.output, written.choice)
            .map(|option| format!("{option} cannot be used with .hb")),
    };
    if let Some(text) = ac_text.or(noise_text).or(pz_text).or(hb_text) {
        return RunOutcome::usage(err, text);
    }
    if let Err(name) = page.choose(&simulation, err) {
        let text = format!("--report-signals: unknown signal '{name}'");
        return RunOutcome::usage_code(err, html_report::UNKNOWN, &text);
    }
    let steady = simulation.settings.pattern.clone();
    if let Some(s) = &steady {
        if !simulation.transient {
            let text = "--steady needs a .tran analysis".to_owned();
            return RunOutcome::usage(err, text);
        }
        if let Err((code, text)) = steady_cmd::check(&simulation.circuit, s) {
            let _ = writeln!(err, "lohuwika: error {code}: {text}");
            return RunOutcome::error(code, text);
        }
    }
    if written.shoot.is_some() && !simulation.transient {
        let text = "--shoot needs a .tran analysis".to_owned();
        return RunOutcome::usage(err, text);
    }
    if !simulation.transient {
        if written.reuse.is_some() {
            return reuse_refused(err);
        }
        // LoHuWiKa#323: `--fixed-step` is not here, it also changes the Newton control.
        let given = [
            (opt.fast.is_some(), "--fast"),
            (opt.max_step.is_some(), "--max-step"),
            (max_steps.is_some(), "--max-steps"),
            (written.output.format == Format::Binary, "--format bin"),
            (written.output.thin.is_some(), "--thin"),
        ];
        if let Some(option) = record_cmd::conflict(&given) {
            let text = format!("{option} needs a .tran analysis");
            return RunOutcome::usage(err, text);
        }
        if written.cache == Some(true) {
            let _ = writeln!(err, "cache: off without .tran");
        }
    }
    let record_none = written.choice.record == record_cmd::Record::None;
    if let Some(fast) = simulation.settings.fast.filter(|_| simulation.transient) {
        mode.asked = Some(fast.level);
        mode.used = Some(fast.level);
        let gear = simulation.settings.method == Method::BDF2;
        if gear {
            simulation.settings = simulation.settings.fast_level(0);
            mode.used = None;
            let _ = writeln!(
                err,
                "notice: fast mode off: method=gear has no guard against drifting oscillations, \
                 result computed in normal mode"
            );
        } else if cosim.config.is_empty() && cosim.power.is_empty() {
            let rel = format!("{:e}", simulation.settings.rel_tol);
            let _ = writeln!(
                err,
                "notice: fast mode, level {}: reltol {rel}, larger errors than normal; \
                 resonators and oscillators may drift",
                fast.level
            );
        } else {
            // The general solver of --cosim and --power has no oscillation guard.
            simulation.settings = simulation.settings.fast_level(0);
            mode.used = None;
            let _ = writeln!(
                err,
                "notice: fast mode off: --cosim and --power run on the general solver, \
                 which has no guard against drifting oscillations"
            );
        }
    }
    let mut keep = None;
    if simulation.parts.is_none() {
        // Unknown `--save`/`.save` signals before the run (with parts: after it, on the
        // columns the parts show).
        let c = &simulation.circuit;
        let currents = c.current_names();
        match save_columns(c.node_names(), &currents, &simulation, &written.save) {
            Ok(columns) => keep = columns,
            Err(failed) => {
                let _ = writeln!(err, "{}", failed.1);
                return RunOutcome::error(&failed.0, failed.1);
            }
        }
    }
    if !simulation.transient && !cosim.power.is_empty() {
        let text = format!("{}: --power needs a .tran analysis", cosim.power);
        let _ = writeln!(err, "lohuwika: error E1401: {text}");
        return RunOutcome::error("E1401", text);
    }
    if !simulation.transient && !cosim.config.is_empty() {
        let text = format!("{}: --cosim needs a .tran analysis", cosim.config);
        let _ = writeln!(err, "lohuwika: error E1027: {text}");
        return RunOutcome::error("E1027", text);
    }
    if !simulation.transient {
        // `.op` alone (LoHuWiKa#061): the operating point CSV instead of the transient.
        let sweep = simulation.dc.take();
        let ac = simulation.ac.take();
        let noise = simulation.noise.take();
        let pz = simulation.pz.take();
        let hb = simulation.hb.take();
        let small = ac.is_some() || noise.is_some() || pz.is_some() || hb.is_some();
        let unchecked = simulation.circuit.is_rated()
                // The data of curves is checked in a sweep too (LoHuWiKa#260).
                || (sweep.is_some() && !simulation.limits.iter().all(PartLimit::is_curve_range))
                || (small && !simulation.limits.is_empty());
        if written.ratings != Ratings::Off && unchecked {
            let _ = writeln!(err, "notice: ratings are checked in a .tran analysis only");
        }
        if !op_out.is_empty() && (sweep.is_some() || small) {
            let op = match op_cmd::compute(&simulation, netlist, err) {
                Ok(op) => op,
                Err(failed) => return failed,
            };
            let text = op_cmd::csv(&op, simulation.parts.as_ref());
            if op_cmd::write_file(op_out, &text).is_err() {
                return cannot_write(err, op_out);
            }
        }
        if let Some(ac) = ac {
            let what = ac_cmd::Analysis {
                netlist,
                save: &written.save,
                choice: written.choice,
                format: written.ac_format.unwrap_or_default(),
                output,
            };
            return ac_cmd::run(&what, &simulation, &ac, out, err);
        }
        if let Some(noise) = noise {
            let what = noise_cmd::Analysis {
                netlist,
                choice: written.choice,
                detail: written.noise_detail,
                output,
            };
            return noise_cmd::run(&what, &simulation, &noise, out, err);
        }
        if let Some(pz) = pz {
            let what = pz_cmd::Analysis {
                netlist,
                choice: written.choice,
                output,
            };
            return pz_cmd::run(&what, &simulation, &pz, out, err);
        }
        if let Some(hb) = hb {
            let what = hb_cmd::Analysis {
                netlist,
                save: &written.save,
                choice: written.choice,
                output,
                time: &written.hb_time,
            };
            return hb_cmd::run(&what, &simulation, &hb, out, err);
        }
        if let Some(sweep) = sweep {
            let what = dc_cmd::Sweep {
                netlist,
                libraries,
                opt,
                save: &written.save,
                shown: &shown,
                choice: written.choice,
                ratings: written.ratings,
                output,
            };
            return dc_cmd::run(&what, &mut simulation, &sweep, out, err);
        }
        let op = match op_cmd::compute(&simulation, netlist, err) {
            Ok(op) => op,
            Err(failed) => return failed,
        };
        let text = op_cmd::csv(&op, simulation.parts.as_ref());
        if record_none {
            // LoHuWiKa#196: no table of values either.
        } else if output.is_empty() {
            let _ = out.write_all(text.as_bytes());
        } else if op_cmd::write_file(output, &text).is_err() {
            return cannot_write(err, output);
        }
        if !op_out.is_empty() && op_cmd::write_file(op_out, &text).is_err() {
            return cannot_write(err, op_out);
        }
        let mut errors = Vec::new();
        let mut found = Found::default();
        if let Some(mut check) = written.ratings.check(&simulation) {
            check.operating_point(&op);
            // The ratings need a run, see the notice.
            let all = check.finish();
            (found.limits, found.events) = (all.limits, all.events);
        }
        let code = written.ratings.conclude(&found, EXIT_OK, &mut errors, err);
        return RunOutcome {
            code,
            outcomes: Vec::new(),
            errors,
            power: Vec::new(),
            limits: found.limits,
        };
    }

    let power = match power_cmd::read(&cosim.power) {
        Ok(p) => p,
        Err(e) => return power_cmd::stop(&e, err),
    };
    // LoHuWiKa#166: stored results (`--cache`, project file) and `--reuse`.
    let sidecar = match cache::read_sidecar(netlist) {
        Ok(s) => s,
        Err(cache::SidecarError::Usage(text)) => {
            return RunOutcome::usage(err, text);
        }
        Err(cache::SidecarError::Input(text)) => {
            let _ = writeln!(err, "{text}");
            return RunOutcome::error(report::INPUT, text);
        }
    };
    // LoHuWiKa#008 R7: `--threads` > project file > automatic; for the solver and the CSV.
    let threads = if written.threads {
        threads
    } else {
        sidecar.threads.unwrap_or(threads)
    };
    simulation.settings.threads = threads.unwrap_or(0);
    simulation.settings.max_ram = written.max_ram.or(sidecar.max_ram).flatten();
    timing.max_ram = simulation.settings.max_ram;
    let solver_only = cosim.config.is_empty() && power.is_empty();
    let mut want_cache = written.cache.unwrap_or(sidecar.cache);
    // LoHuWiKa#173: the detection is a run of its own, before the shooting.
    let mut probe = None;
    if written.shoot_auto {
        match shoot_cmd::find_period(&mut simulation, err) {
            Ok(p) => probe = Some(p),
            Err(e) => return simulation_failed(err, netlist, &e),
        }
    }
    let steady = steady.filter(|_| probe.is_none());
    if want_cache && steady.is_some() {
        // A stored result has no report of the detection.
        let _ = writeln!(err, "cache: off for --steady");
        want_cache = false;
    }
    if want_cache && written.shoot.is_some() {
        // A stored result has no comment line.
        let _ = writeln!(err, "cache: off for --shoot");
        want_cache = false;
    }
    if want_cache && !solver_only {
        let what = if cosim.config.is_empty() {
            "--power"
        } else {
            "co-simulation"
        };
        let _ = writeln!(err, "cache: off for {what}");
    }
    if written.reuse.is_some() && !solver_only {
        return reuse_refused(err);
    }
    if record_none {
        if want_cache {
            let _ = writeln!(err, "cache: off for --record none");
        }
        return record_cmd::simulate(
            netlist,
            &simulation,
            written.ratings,
            mode,
            timing,
            progress,
            err,
        );
    }
    let store = (want_cache && solver_only && written.reuse.is_none()).then(|| cache::Store {
        dir: sidecar.dir.clone().unwrap_or_else(cache::default_dir),
        min_seconds: sidecar.min_seconds,
        max_bytes: sidecar.max_bytes,
        name: cache::entry_name,
    });
    let path = std::fs::canonicalize(netlist)
        .map_or_else(|_| netlist.to_owned(), |p| p.display().to_string());
    let key = (store.is_some()
        || written.reuse.is_some()
        || (solver_only && written.output.format == Format::Binary))
        .then(|| cache::key_text(netlist, &simulation, libraries));
    let mut file_extra = None;
    let begin = Instant::now();
    // The ratings and the HTML report see every column.
    let every = written.ratings.check(&simulation).is_some() || page.wanted.is_some();
    // Measurements, spectra and library parts need the samples one by one.
    let plain =
        simulation.parts.is_none() && simulation.measures.is_empty() && simulation.ffts.is_empty();
    // LoHuWiKa#195: a part of the waveform. Row by row where nothing needs the other rows.
    let chosen = match written.choice.plan(&simulation, &written.save) {
        Ok(c) => c,
        Err(failed) => {
            let _ = writeln!(err, "{}", failed.1);
            return RunOutcome::error(&failed.0, failed.1);
        }
    };
    let whole = !solver_only || store.is_some() || written.reuse.is_some() || page.wanted.is_some();
    let part = chosen
        .as_ref()
        .filter(|_| !whole && record_cmd::streams(&simulation, err));
    // Measurements and ratings of such a run.
    let mut seen = None;
    let mut table = None;
    // Co-simulation: the parts of its time.
    let mut parts = None;
    let result = if let Some(part) = part {
        let mut warning = String::new();
        let ran = record_cmd::run(
            &simulation,
            written.ratings,
            Some(part),
            record_cmd::Record::All,
            None,
            progress.as_deref_mut().map(|p| p as &mut dyn RowSink),
            &mut warning,
        );
        print_warnings(err, "", &warning);
        let m = match ran {
            Ok(m) => m,
            Err(record_cmd::Failed::Refused(code, line)) => {
                let _ = writeln!(err, "{line}");
                return RunOutcome::failed(vec![code]);
            }
            Err(record_cmd::Failed::Run(e, _)) if e.message().starts_with(OUT_OF_ROOM) => {
                let _ = writeln!(err, "{netlist}: error: {}", e.message());
                return RunOutcome::error(report::RUN, e.message().to_owned());
            }
            Err(record_cmd::Failed::Run(e, found)) => {
                written
                    .ratings
                    .limit_lines(&found.limits.unwrap_or_default(), err);
                return simulation_failed(err, netlist, &e);
            }
        };
        mode.ran(m.ran.fast, m.ran.fallback, err);
        m.time(begin, timing);
        table = m.table;
        seen = Some((m.outcomes, m.violations));
        m.ran.result
    } else if cosim.config.is_empty() && !power.is_empty() {
        match power_cmd::run(netlist, &mut simulation, &power, err) {
            Ok(r) => r,
            Err(failed) => return failed,
        }
    } else if cosim.config.is_empty() {
        let mut warning = String::new();
        let mut loaded = None;
        let take = cache::Take {
            // Ratings and the HTML report read every column (LoHuWiKa#256).
            keep: keep.clone().filter(|_| plain && !every),
            threads: threads.unwrap_or(usize::MAX).min(cores::allowed_cores()),
        };
        if let (Some(file), Some(key)) = (&written.reuse, &key) {
            match cache::reuse(file, key, &take) {
                Ok(l) => loaded = Some(l),
                Err((code, text)) => {
                    let _ = if code.starts_with('E') {
                        writeln!(err, "lohuwika: error {code}: {text}")
                    } else {
                        writeln!(err, "lohuwika: error: {text}")
                    };
                    return RunOutcome::error(&code, text);
                }
            }
        } else if let (Some(st), Some(key)) = (&store, &key) {
            match st.lookup(&path, &key.text, &take, err) {
                cache::Lookup::Hit(l) => {
                    let _ = writeln!(err, "cache: hit, result of {}", l.date.text());
                    loaded = Some(*l);
                }
                cache::Lookup::Miss(Some(line)) => {
                    let _ = writeln!(err, "{line}");
                }
                cache::Lookup::Miss(None) => {}
            }
        }
        let hit = loaded.is_some();
        // The lookup is no run time (LoHuWiKa#228).
        let after_lookup = Instant::now();
        let (c, cfg) = (&simulation.circuit, &simulation.settings);
        // LoHuWiKa#165: without measurements the table keeps only the saved columns.
        let keep = keep.filter(|_| plain && store.is_none() && !every);
        let ran = match (loaded, keep, progress.as_deref_mut()) {
            (Some(l), _, _) => {
                warning = l.warning;
                Ok(l.table)
            }
            (None, keep, Some(p)) => c.run_table_watched(cfg, &mut warning, keep, p),
            (None, Some(keep), None) => c.run_table_keeping(cfg, &mut warning, keep),
            (None, None, None) => c.run_table_with_warning(cfg, &mut warning),
        };
        print_warnings(err, "", &warning);
        match ran {
            Ok(mut t) => {
                if let Some(key) = &key {
                    let solve = if hit { begin } else { after_lookup }.elapsed();
                    if let (Some(st), false) = (&store, hit) {
                        if st.store(&path, &key.text, &t, &warning, solve, err) {
                            let _ = writeln!(err, "cache: stored");
                        }
                    }
                    if written.output.format == Format::Binary {
                        let shown = simulation.shown_columns().1;
                        let width = t.result.nodes.len() + t.result.currents.len();
                        file_extra = cache::order_in_file(&shown, width).map(|order| {
                            cache::extra_for_file(key, &path, &t, &warning, solve, &order)
                        });
                    }
                }
                mode.ran(t.fast, t.fallback, err);
                timing.plan = t.plan;
                timing.solve = begin.elapsed().saturating_sub(t.plan);
                timing.samples = t.len();
                timing.fallback = t.fallback;
                timing.spilled = t.spilled_bytes();
                if plain {
                    let result = std::mem::take(&mut t.result);
                    t.result.nodes.clone_from(&result.nodes);
                    t.result.currents.clone_from(&result.currents);
                    table = Some(t);
                    result
                } else {
                    t.into_samples()
                }
            }
            Err(e) if e.message().starts_with(OUT_OF_ROOM) => {
                // LoHuWiKa#165: the results fit neither into RAM nor into the temporary file.
                let _ = writeln!(err, "{netlist}: error: {}", e.message());
                return RunOutcome::error(report::RUN, e.message().to_owned());
            }
            Err(e) => {
                ratings_cmd::before_failure(written.ratings, &simulation, err);
                return simulation_failed(err, netlist, &e);
            }
        }
    } else {
        match cosim_cmd::run(netlist, &mut simulation, cosim, &power, err) {
            cosim_cmd::Ran::Done(r, times) => {
                parts = Some(times);
                r
            }
            cosim_cmd::Ran::Failed(failed) => return failed,
            cosim_cmd::Ran::Stopped { result, at, failed } => {
                comm_cmd::report(
                    &result.link_violations,
                    false,
                    EXIT_OK,
                    &mut Vec::new(),
                    err,
                );
                let result = simulation.shown(&result);
                let stopped = |w: &mut dyn Write| -> std::io::Result<()> {
                    write_csv(&result, simulation.start, w)?;
                    let mut line = String::from("# stopped at ");
                    csv::push_g10(&mut line, at);
                    line.push_str(" s\n");
                    w.write_all(line.as_bytes())
                };
                if output.is_empty() {
                    let _ = stopped(out);
                } else {
                    let written = File::create(output).and_then(|f| {
                        let mut w = BufWriter::new(f);
                        stopped(&mut w)?;
                        w.flush()
                    });
                    if written.is_err() {
                        return cannot_write(err, output);
                    }
                }
                return failed;
            }
        }
    };
    if !cosim.config.is_empty() || !power.is_empty() {
        timing.solve = begin.elapsed();
        if let Some(t) = parts {
            (timing.exchange, timing.emulator) = (t.exchange(), t.emulator);
            timing.fallback = Some("pin drivers");
            timing.solve = timing.solve.saturating_sub(t.exchange() + t.emulator);
        }
        timing.samples = result.samples.len();
    }
    timing.counters(&result);
    print_notices(err, "", &result.notices);
    if let Some(p) = &mut progress {
        p.finished(&result);
    }
    steady_cmd::print(result.pattern.as_deref(), steady.as_ref(), err);
    let replayed = result.period_cache.as_deref();
    period_cmd::print(replayed, result.pattern.as_deref(), err);
    let (outcomes, violations) = match seen {
        Some((outcomes, violations)) => (Some(outcomes), violations),
        None => {
            let check = written.ratings.check(&simulation);
            (None, ratings_cmd::found(check, table.as_ref(), &result))
        }
    };
    let span = written
        .choice
        .window
        .unwrap_or((simulation.start, simulation.settings.stop));
    page.fill(span, &violations, table.as_ref(), &result);
    let begin = Instant::now();
    let table = table.unwrap_or_else(|| Table::from_samples(&simulation.shown(&result)));
    let mut options = written.output.clone();
    let found = result.shoot.as_deref();
    options.comment = found
        .map(|f| shoot_cmd::comment(f, probe.as_deref()))
        .or_else(|| period_cmd::comment(result.period_cache.as_deref()));
    if let Some(c) = chosen {
        options.window = c.window;
        options.save = table.kept().is_none().then_some(c.shown);
        options.head = Some(c.head);
    } else if table.kept().is_none() {
        match save_columns(
            &table.result.nodes,
            &table.result.currents,
            &simulation,
            &written.save,
        ) {
            Ok(columns) => options.save = columns,
            Err(failed) => {
                let _ = writeln!(err, "{}", failed.1);
                return RunOutcome::error(&failed.0, failed.1);
            }
        }
    }
    if cache::key_for_file(&options, &table, simulation.start) {
        // LoHuWiKa#166 R2: a complete binary result can be given to `--reuse`.
        options.extra = file_extra;
    }
    let rows = if output.is_empty() {
        // Like the C++ tool, a failing standard output is not checked.
        table_file::write(&table, simulation.start, &options, threads, out).ok()
    } else {
        // The pieces are large: no buffer in between.
        let written = File::create(output).and_then(|mut f| {
            table_file::write(&table, simulation.start, &options, threads, &mut f)
        });
        match written {
            Ok(w) => Some(w),
            Err(_) => return cannot_write(err, output),
        }
    };
    if let (Some(w), Some(_)) = (rows, options.thin) {
        let _ = writeln!(err, "notice: --thin kept {} of {} rows", w.after, w.before);
    }
    timing.output = begin.elapsed();
    if !op_out.is_empty() {
        let op = match op_cmd::compute(&simulation, netlist, err) {
            Ok(op) => op,
            Err(failed) => return failed,
        };
        if op_cmd::write_file(op_out, &op_cmd::csv(&op, simulation.parts.as_ref())).is_err() {
            return cannot_write(err, op_out);
        }
    }
    let (code, outcomes) = match outcomes {
        Some(outcomes) => measure_cmd::report_outcomes(outcomes, err),
        None => measure_cmd::report(&simulation.measures, &result, err),
    };
    let mut errors = measure_cmd::errors(code, &outcomes);
    let code = written
        .ratings
        .conclude(&violations, code, &mut errors, err);
    let links = &result.link_violations;
    let code = comm_cmd::report(links, written.strict, code, &mut errors, err);
    let (failed, fft_errors) = fft_cmd::report(&simulation.ffts, &result, &written.fft_out, err);
    errors.extend(fft_errors);
    RunOutcome {
        code: if failed == EXIT_OK { code } else { failed },
        outcomes,
        errors,
        power: power_cmd::usage(&simulation.power, &result),
        limits: violations.limits,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_args(args: &[&str]) -> (i32, String) {
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        let mut err = Vec::new();
        let code = run_command(&args, &mut Vec::new(), &mut err);
        (code, String::from_utf8(err).expect("text"))
    }

    fn usage(what: &str) -> (i32, String) {
        let text = format!("lohuwika: error: {what}\nRun 'lohuwika --help' for usage.\n");
        (EXIT_USAGE, text)
    }

    #[test]
    fn power_needs_a_file_name() {
        let got = run_args(&["--power"]);
        assert_eq!(got, usage("option --power needs a file name"));
        // With a name the options pass, only the netlist is missing.
        let got = run_args(&["--power", "p.csv"]);
        assert_eq!(got, usage("run needs a netlist file"));
    }

    #[test]
    fn binary_output_needs_a_file_and_no_cosim() {
        let want = usage("option --format bin needs -o and excludes --cosim");
        let bin = ["--format", "bin", "no-such.cir"];
        assert_eq!(run_args(&bin), want);
        let cosim = [&bin[..], &["-o", "o.bin", "--cosim", "c.toml"]].concat();
        assert_eq!(run_args(&cosim), want);
        // With -o alone the netlist is read; it is not there.
        let (code, text) = run_args(&[&bin[..], &["-o", "o.bin"]].concat());
        assert_eq!(code, EXIT_INPUT, "{text}");
        assert!(text.contains("no-such.cir"), "{text}");
    }
}
