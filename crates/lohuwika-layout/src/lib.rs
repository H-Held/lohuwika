// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Layout analysis on the saved KiCad 10 board file (LoHuWiKa#032): reader, config file, stable
//! JSON, baseline compare. One module per tool, see [`TOOLS`]. CLI and format: `docs/api/layout.md`.
//!
//! ```no_run
//! use lohuwika_layout::{run, Options};
//! let out = run(&Options::new("info", "board.kicad_pcb")).expect("layout info");
//! print!("{}", out.stdout);
//! ```

pub mod apply;
pub mod board;
pub mod coil;
pub mod config;
pub mod copper;
pub mod crossings;
pub mod dc;
pub mod decoupling;
pub mod field;
pub mod geom;
mod hot_loop;
pub mod info;
pub mod ipc2221;
pub mod json;
pub mod kelvin;
pub mod live;
pub mod loops;
pub mod mech;
pub mod nearfield;
pub mod parasitics;
pub mod peec;
pub mod png;
mod reference;
pub mod scenario;
pub mod sexpr;
pub mod sha256;
pub mod stray;
pub mod thermal;

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use json::{fmt4, J};

/// Tools of `lohuwika layout`.
pub const TOOLS: [&str; 12] = [
    "info",
    "dc",
    "field",
    "crossings",
    "kelvin",
    "loops",
    "decoupling",
    "stray",
    "hf",
    "thermal",
    "coil",
    "peec",
];
/// Entries kept per list with `--detail summary`.
pub const SUMMARY_ENTRIES: usize = 10;
/// Hint in a shortened answer.
pub const SUMMARY_HINT: &str = "use --detail full";
/// Folder of the baselines, next to the board.
pub const BASELINE_DIR: &str = ".lohuwika-layout";

/// Exit code: run ok (findings are not errors).
pub const EXIT_OK: i32 = 0;
/// Exit code: input or config error.
pub const EXIT_INPUT: i32 = 1;
/// Exit code: `--compare` without baseline.
pub const EXIT_NO_BASELINE: i32 = 2;
/// Exit code: findings with `--strict`.
pub const EXIT_FINDINGS: i32 = 3;
/// Exit code: option that the tool does not have.
pub const EXIT_USAGE: i32 = 2;

/// Error with code `E07xx` and exit code (R7). Text: `error <code>: <message>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutError {
    pub code: &'static str,
    pub message: String,
    pub exit: i32,
}

impl LayoutError {
    pub fn input(code: &'static str, message: String) -> Self {
        Self {
            code,
            message,
            exit: EXIT_INPUT,
        }
    }
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error {}: {}", self.code, self.message)
    }
}

/// `--detail` (R8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Full,
    Summary,
}

impl Detail {
    pub fn as_str(self) -> &'static str {
        match self {
            Detail::Full => "full",
            Detail::Summary => "summary",
        }
    }
}

/// Which direction of a value is better (R6). Defined by each tool per value name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Lower,
    Higher,
    /// The value closer to 0 (errors with a sign).
    NearZero,
    /// Neither: a change beyond `same_percent` is `changed`.
    None,
}

/// What a tool returns before the common fields are added.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolOutput {
    /// Object, or a list (`kelvin`); lists are ordered worst first.
    pub results: J,
    pub findings: Vec<J>,
    pub warnings: Vec<String>,
}

/// Command line of one layout run.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub tool: String,
    pub board: PathBuf,
    pub config: Option<PathBuf>,
    pub group: Option<String>,
    pub json: bool,
    pub save_baseline: bool,
    pub compare: bool,
    pub detail: Detail,
    /// `dc`: loss per cell file (`--loss-out`).
    pub loss_out: Option<PathBuf>,
    /// `dc`: current density image (`--png <file>`).
    pub png: Option<PathBuf>,
    /// `field`: directory of one image per copper layer (`--png-dir <dir>`). `thermal`: of the images
    /// of [`Options::png_every`].
    pub png_dir: Option<PathBuf>,
    /// `field`, `thermal`: interactive HTML viewer (`--view`, LoHuWiKa#046).
    pub view: Option<PathBuf>,
    /// `field`: reference net of the potential (`--ref-net`).
    pub ref_net: Option<String>,
    /// `dc`: check the track widths with IPC-2221 (`--ipc-check`, LoHuWiKa#068); the value is
    /// the temperature rise in K (`--delta-t`), above 0 and at most 100.
    pub ipc_check: Option<f64>,
    /// `kelvin`: `[[kelvin]]` blocks for the parts that look like shunts (`--suggest`,
    /// LoHuWiKa#085) instead of the check. `loops`: the pads of [`Options::nets`].
    pub suggest: bool,
    /// `kelvin`: sense errors from the DC current distribution (`--dc`, LoHuWiKa#086).
    pub dc: bool,
    /// `loops --suggest`: nets whose pads are wanted (`--nets`, LoHuWiKa#033).
    pub nets: Vec<String>,
    /// `loops`, `stray`: CSV of `lohuwika run` with the currents (`--sim`).
    pub sim: Option<PathBuf>,
    /// `decoupling`: more entries `CAP:IC,CAP:IC` for this run (`--assign`, LoHuWiKa#034).
    pub assign: Option<String>,
    /// `decoupling`: compare with the reference layout of the library part (`--reference`,
    /// LoHuWiKa#101).
    pub reference: bool,
    /// `decoupling --reference`: what `--apply` did or would do, for the answer (LoHuWiKa#102). The board
    /// file already has it.
    pub apply: Option<apply::Plan>,
    /// `decoupling`: write the entries of [`Options::assign`] into the config file
    /// (`--save-config`).
    pub save_config: bool,
    /// `stray`: nets to look at instead of those of the config (`--victims`, LoHuWiKa#110).
    pub victims: Vec<String>,
    /// `hf`, `field`: frequencies of `--freq` as given (LoHuWiKa#049, LoHuWiKa#047).
    pub freq: Option<String>,
    /// `thermal`: length of the run in s (`--t-end`, LoHuWiKa#037).
    pub t_end: Option<f64>,
    /// `thermal`: calculate the steady state (`--steady`).
    pub steady: bool,
    /// `thermal`: one row per time step (`--csv`).
    pub csv: Option<PathBuf>,
    /// `thermal`: an image every so many seconds (`--png-every`).
    pub png_every: Option<f64>,
    /// `coil`: file with one subcircuit per coil (`--netlist`, LoHuWiKa#178).
    pub netlist: Option<PathBuf>,
    /// `peec`: `--reduce <order>`, `--ports <list>`, `--fmax <hz>` as given and `-o <file>`
    /// (LoHuWiKa#080).
    pub reduce: Option<String>,
    pub ports: Option<String>,
    pub fmax: Option<String>,
    pub out: Option<PathBuf>,
    /// `--strict`: [`Outcome::exit`] is [`EXIT_FINDINGS`] when there are findings.
    pub strict: bool,
}

impl Options {
    pub fn new(tool: &str, board: impl Into<PathBuf>) -> Self {
        Self {
            tool: tool.to_owned(),
            board: board.into(),
            config: None,
            group: None,
            json: false,
            save_baseline: false,
            compare: false,
            detail: Detail::Full,
            loss_out: None,
            png: None,
            png_dir: None,
            view: None,
            ref_net: None,
            ipc_check: None,
            suggest: false,
            dc: false,
            nets: Vec::new(),
            sim: None,
            assign: None,
            reference: false,
            apply: None,
            save_config: false,
            victims: Vec::new(),
            freq: None,
            t_end: None,
            steady: false,
            csv: None,
            png_every: None,
            netlist: None,
            reduce: None,
            ports: None,
            fmax: None,
            out: None,
            strict: false,
        }
    }
}

/// Result of a run: text for standard output and warnings (already in the JSON).
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub stdout: String,
    pub warnings: Vec<String>,
    /// Exit code: [`EXIT_OK`], or [`EXIT_FINDINGS`].
    pub exit: i32,
}

/// Baseline path: `<board dir>/.lohuwika-layout/baseline-<tool>[-<group>].json` (R6).
pub fn baseline_path(board: &Path, tool: &str, group: Option<&str>) -> PathBuf {
    let name = match group {
        Some(g) => format!("baseline-{tool}-{g}.json"),
        None => format!("baseline-{tool}.json"),
    };
    board.with_file_name(BASELINE_DIR).join(name)
}

/// E0709 when the baseline at `path` belongs to another board than `board` (LoHuWiKa#306). A baseline
/// that names no board counts as one of this board.
fn check_owner(path: &Path, board: &Path) -> Result<(), LayoutError> {
    let base = std::fs::read(path).ok();
    let base = base.and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let owner = base.as_ref().and_then(|b| b.get("board")?.as_str());
    let name = file_name(board);
    let Some(owner) = owner.filter(|o| *o != name) else {
        return Ok(());
    };
    // The same file under another name: a link, or other case where that does not count.
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    if real(board).is_some_and(|b| real(&board.with_file_name(owner)) == Some(b)) {
        return Ok(());
    }
    Err(LayoutError::input(
        "E0709",
        format!(
            "baseline '{}' belongs to board '{owner}', not '{name}'; delete the file if the board \
             was renamed",
            path.display()
        ),
    ))
}

/// File name only, so that outputs and baselines hold no local paths.
fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

/// Run one layout tool.
pub fn run(opts: &Options) -> Result<Outcome, LayoutError> {
    if !TOOLS.contains(&opts.tool.as_str()) {
        return Err(LayoutError {
            code: "E0706",
            message: format!(
                "unknown layout tool '{}' (tools: {})",
                opts.tool,
                TOOLS.join(", ")
            ),
            exit: EXIT_INPUT,
        });
    }
    let (board, bytes) = board::read(&opts.board)?;
    let mut cfg = config::load(opts.config.as_deref(), &opts.board)?;
    cfg.check_names(&board)?;
    let usage = |message: String| LayoutError {
        code: "E0706",
        message,
        exit: EXIT_USAGE,
    };
    if opts.tool == "field" && opts.loss_out.is_some() {
        return Err(usage(
            "--loss-out is an option of the tool dc, not 'field'".to_owned(),
        ));
    }
    if opts.tool == "field" && opts.png.is_some() {
        return Err(usage(
            "--png is an option of the tool dc; field writes one image per layer with --png-dir <dir>"
                .to_owned(),
        ));
    }
    let heat = opts.tool == "thermal";
    if !heat && opts.png_every.or(opts.t_end).is_some()
        || !heat && (opts.steady || opts.csv.is_some())
    {
        return Err(usage(format!(
            "--t-end, --steady, --csv and --png-every are options of the tool thermal, not '{}'",
            opts.tool
        )));
    }
    if heat {
        for (name, value) in [("--t-end", opts.t_end), ("--png-every", opts.png_every)] {
            if value.is_some_and(|v| !(v.is_finite() && v > 0.0)) {
                return Err(usage(format!("{name} must be a number > 0")));
            }
        }
        if opts.t_end.is_none() && !opts.steady {
            return Err(usage("thermal needs --t-end <s> or --steady".to_owned()));
        }
        if opts.png_every.is_some() != opts.png_dir.is_some() {
            return Err(usage(
                "--png-every <s> and --png-dir <dir> need each other".to_owned(),
            ));
        }
        if opts.png_every.is_some() && opts.t_end.is_none() {
            return Err(usage("--png-every needs --t-end <s>".to_owned()));
        }
    }
    if opts.tool != "field" && !heat && opts.png_dir.is_some() {
        return Err(usage(format!(
            "--png-dir is an option of the tool field, not '{}'",
            opts.tool
        )));
    }
    if opts.tool != "field" && (opts.view.is_some() && !heat || opts.ref_net.is_some()) {
        return Err(usage(format!(
            "--view and --ref-net are options of the tool field, not '{}'",
            opts.tool
        )));
    }
    if !["dc", "field"].contains(&opts.tool.as_str())
        && (opts.loss_out.is_some() || opts.png.is_some())
    {
        return Err(usage(format!(
            "--loss-out and --png are options of the tool dc, not '{}'",
            opts.tool
        )));
    }
    if opts.tool != "dc" && opts.ipc_check.is_some() {
        return Err(usage(format!(
            "--ipc-check is an option of the tool dc, not '{}'",
            opts.tool
        )));
    }
    if opts.ipc_check.is_some_and(|t| !(t > 0.0 && t <= 100.0)) {
        return Err(LayoutError {
            code: "E0960",
            message: "--delta-t must be in (0, 100] K".to_owned(),
            exit: EXIT_USAGE,
        });
    }
    if opts.suggest {
        if !["kelvin", "loops"].contains(&opts.tool.as_str()) {
            return Err(usage(format!(
                "--suggest is an option of the tools kelvin and loops, not '{}'",
                opts.tool
            )));
        }
        if opts.compare || opts.save_baseline {
            return Err(usage(
                "--suggest does not work with --compare or --save-baseline".to_owned(),
            ));
        }
    }
    if opts.dc && opts.tool != "kelvin" {
        return Err(usage(format!(
            "--dc is an option of the tool kelvin, not '{}'",
            opts.tool
        )));
    }
    if opts.dc && opts.suggest {
        return Err(usage("--suggest does not work with --dc".to_owned()));
    }
    if opts.tool != "stray" && !opts.victims.is_empty() {
        return Err(usage(format!(
            "--victims is an option of the tool stray, not '{}'",
            opts.tool
        )));
    }
    if !["hf", "field"].contains(&opts.tool.as_str()) && opts.freq.is_some() {
        return Err(usage(format!(
            "--freq is an option of the tools hf and field, not '{}'",
            opts.tool
        )));
    }
    if opts.tool == "hf" && opts.freq.is_none() {
        return Err(usage("hf needs --freq <list>".to_owned()));
    }
    if opts.tool != "coil" && opts.netlist.is_some() {
        return Err(usage(format!(
            "--netlist is an option of the tool coil, not '{}'",
            opts.tool
        )));
    }
    let peec_opts = [&opts.reduce, &opts.ports, &opts.fmax];
    let any_peec = peec_opts.iter().any(|o| o.is_some()) || opts.out.is_some();
    if opts.tool != "peec" && any_peec {
        return Err(usage(format!(
            "--reduce, --ports, --fmax and -o are options of the tool peec, not '{}'",
            opts.tool
        )));
    }
    if opts.tool == "peec" && (opts.reduce.is_none() || opts.ports.is_none() || opts.out.is_none())
    {
        return Err(usage(
            "peec needs --reduce <order>, --ports <plus>:<minus>,... and -o <model.cir>".to_owned(),
        ));
    }
    let sim = opts.sim.is_some() && opts.tool != "stray";
    if opts.tool != "loops" && (sim || !opts.nets.is_empty()) {
        return Err(usage(format!(
            "--sim and --nets are options of the tool loops, not '{}'",
            opts.tool
        )));
    }
    if opts.tool == "loops" && opts.suggest == opts.nets.is_empty() {
        let (a, b) = if opts.suggest {
            ("--suggest", "--nets <n1,n2,...>")
        } else {
            ("--nets", "--suggest")
        };
        return Err(usage(format!("{a} needs {b}")));
    }
    if opts.reference && opts.tool != "decoupling" {
        return Err(usage(format!(
            "--reference is an option of the tool decoupling, not '{}'",
            opts.tool
        )));
    }
    let assign = opts.assign.as_deref();
    if opts.tool != "decoupling" && (assign.is_some() || opts.save_config) {
        return Err(usage(format!(
            "--assign and --save-config are options of the tool decoupling, not '{}'",
            opts.tool
        )));
    }
    if opts.save_config && assign.is_none() {
        return Err(usage(
            "--save-config needs --assign <CAP:IC,...>".to_owned(),
        ));
    }
    if assign.is_some() && opts.group.is_some() {
        return Err(usage("--assign does not work with --group".to_owned()));
    }
    let mut added = Vec::new();
    if let Some(list) = assign {
        // An entry of the config wins: it may name the pins.
        for d in decoupling::assigned(list)? {
            let same = |c: &config::Decoupling| c.ic == d.ic && c.caps().any(|cap| *cap == d.cap);
            if !cfg.decoupling.iter().any(same) {
                cfg.decoupling.push(d.clone());
                added.push(d);
            }
        }
        cfg.check_names(&board)?;
    }
    let entries = cfg.entries_for(&opts.tool, opts.group.as_deref())?;
    let base_path = baseline_path(&opts.board, &opts.tool, opts.group.as_deref());
    if opts.compare || opts.save_baseline {
        // Before the tool runs: it may write files of its own.
        check_owner(&base_path, &opts.board)?;
    }
    let (out, direction): (ToolOutput, fn(&str) -> Direction) = match opts.tool.as_str() {
        "dc" => (
            dc::run(
                &board,
                &cfg.dc,
                opts.loss_out.as_deref(),
                opts.png.as_deref(),
                opts.ipc_check,
            )?,
            dc::direction,
        ),
        "field" => (
            field::run(
                &board,
                &cfg,
                opts.ref_net.as_deref(),
                opts.view.as_deref(),
                opts.png_dir.as_deref(),
                opts.freq.as_deref(),
            )?,
            field::direction,
        ),
        "crossings" => (crossings::run(&board, &cfg.crossings), crossings::direction),
        "kelvin" | "loops" if opts.suggest => {
            let (text, results) = if opts.tool == "loops" {
                loops::suggest(&board, &opts.nets)?
            } else {
                kelvin::suggest(&board)
            };
            if !opts.json {
                return Ok(Outcome {
                    stdout: text,
                    warnings: Vec::new(),
                    exit: EXIT_OK,
                });
            }
            let out = ToolOutput {
                results,
                findings: Vec::new(),
                warnings: Vec::new(),
            };
            (out, kelvin::direction)
        }
        "kelvin" => {
            let shunts = cfg.kelvin_for(opts.group.as_deref())?;
            let out = if opts.dc {
                let taps = cfg.sense_for(opts.group.as_deref())?;
                kelvin::run_dc(&board, &shunts, &taps, &cfg.dc)?
            } else {
                kelvin::run(&board, &shunts)?
            };
            (out, kelvin::direction)
        }
        "loops" => {
            let list = cfg.loops_for(opts.group.as_deref())?;
            (
                loops::run(&board, &list, opts.sim.as_deref())?,
                loops::direction,
            )
        }
        "decoupling" => (
            {
                let group = opts.group.as_deref();
                let mut out = decoupling_all(&board, &cfg, group, opts.reference)?;
                if let Some(plan) = &opts.apply {
                    plan.add(&mut out);
                }
                out
            },
            decoupling::direction,
        ),
        "stray" => {
            let list = cfg.inductors_for(opts.group.as_deref())?;
            let all = opts.group.is_none();
            let sim = opts.sim.as_deref();
            (
                stray::run(&board, &cfg, (&list, all), &opts.victims, sim)?,
                stray::direction,
            )
        }
        "hf" => (
            peec::run(&board, &cfg, opts.freq.as_deref().unwrap_or_default())?,
            peec::direction,
        ),
        "thermal" => {
            let root = sexpr::parse(&String::from_utf8_lossy(&bytes))
                .map_err(|e| LayoutError::input("E0701", e))?;
            let request = thermal::Request {
                t_end: opts.t_end,
                steady: opts.steady,
                csv: opts.csv.as_deref(),
                png: opts.png_every.zip(opts.png_dir.as_deref()),
                view: opts.view.as_deref(),
            };
            (
                thermal::run(&board, &root, &cfg, &request)?,
                thermal::direction,
            )
        }
        "coil" => {
            let list = cfg.coils_for(opts.group.as_deref())?;
            let name = file_name(&opts.board);
            let netlist = opts.netlist.as_deref().map(|p| (p, name.as_str()));
            (coil::run(&board, &list, &cfg.dc, netlist)?, coil::direction)
        }
        "peec" => {
            let req = peec::prima::Request {
                order: opts.reduce.as_deref().unwrap_or_default(),
                ports: opts.ports.as_deref().unwrap_or_default(),
                fmax: opts.fmax.as_deref(),
                out: opts.out.as_deref().unwrap_or(Path::new("")),
                board_name: &file_name(&opts.board),
            };
            (
                peec::prima::run(&board, &cfg, &req)?,
                peec::prima::direction,
            )
        }
        _ => (info::run(&board, &entries), info::direction),
    };
    // The answer names the config file and its hash. It is written when nothing else can fail.
    let mut to_save = None;
    if opts.save_config && !added.is_empty() {
        let added = config::add_decoupling(&cfg, &added, &opts.board)?;
        cfg = added.config.clone();
        to_save = Some(added);
    }

    let mut doc = BTreeMap::new();
    doc.insert("tool".to_owned(), J::str(&opts.tool));
    doc.insert("board".to_owned(), J::Str(file_name(&opts.board)));
    doc.insert("board_sha256".to_owned(), J::Str(sha256::hex(&bytes)));
    let has_cfg = !cfg.sha256.is_empty();
    doc.insert(
        "config".to_owned(),
        if has_cfg {
            J::Str(file_name(&cfg.path))
        } else {
            J::Null
        },
    );
    doc.insert(
        "config_sha256".to_owned(),
        if has_cfg {
            J::Str(cfg.sha256.clone())
        } else {
            J::Null
        },
    );
    doc.insert(
        "group".to_owned(),
        opts.group.as_deref().map_or(J::Null, J::str),
    );
    let mut warnings = out.warnings.clone();
    let full = with_body(
        &doc,
        out.results.clone(),
        out.findings.clone(),
        "full",
        false,
        &warnings,
    );

    let mut results = out.results;
    if opts.compare {
        let text = std::fs::read_to_string(&base_path).map_err(|_| LayoutError {
            code: "E0704",
            message: format!(
                "no baseline at '{}'; run with --save-baseline first",
                base_path.display()
            ),
            exit: EXIT_NO_BASELINE,
        })?;
        let base: serde_json::Value = serde_json::from_str(&text).map_err(|e| {
            LayoutError::input(
                "E0707",
                format!("baseline '{}' is not valid JSON: {e}", base_path.display()),
            )
        })?;
        let base = J::from_value(&base);
        if base.get("board_sha256") != doc.get("board_sha256") {
            warnings.push("board changed since baseline (sha256 differs)".to_owned());
        }
        if base.get("config_sha256") != doc.get("config_sha256") {
            warnings.push("config changed since baseline (sha256 differs)".to_owned());
        }
        // The baseline holds written numbers: compare the same precision.
        results = compare(
            &results.as_written(),
            base.get("results"),
            cfg.same_percent,
            &direction,
        );
        doc.insert(
            "compare".to_owned(),
            J::obj([
                (
                    "baseline",
                    J::Str(format!("{BASELINE_DIR}/{}", file_name(&base_path))),
                ),
                ("same_percent", J::Num(cfg.same_percent)),
            ]),
        );
    }

    let applied = opts.apply.as_ref().map(|p| p.summary(&out.findings));
    let mut findings = out.findings;
    let exit = if opts.strict && !findings.is_empty() {
        EXIT_FINDINGS
    } else {
        EXIT_OK
    };
    let mut truncated = false;
    if opts.detail == Detail::Summary {
        truncated |= shorten(&mut findings);
        truncated |= shorten_all(&mut results);
    }
    let doc = with_body(
        &doc,
        results,
        findings,
        opts.detail.as_str(),
        truncated,
        &warnings,
    );

    if let Some(added) = &to_save {
        added.write()?;
    }
    if opts.save_baseline {
        let save = || -> std::io::Result<()> {
            if let Some(dir) = base_path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&base_path, full.to_text())
        };
        save().map_err(|e| {
            if let Some(added) = &to_save {
                added.undo();
            }
            LayoutError::input(
                "E0708",
                format!("cannot write baseline '{}': {e}", base_path.display()),
            )
        })?;
    }

    let stdout = if opts.json {
        doc.to_text()
    } else {
        let line = applied.map_or_else(String::new, |line| format!("{line}\n"));
        text_report(&doc) + &line
    };
    Ok(Outcome {
        stdout,
        warnings,
        exit,
    })
}

/// Tool `decoupling`: capacitors, hot loops and the reference layouts.
fn decoupling_all(
    board: &board::Board,
    cfg: &config::Config,
    group: Option<&str>,
    reference: bool,
) -> Result<ToolOutput, LayoutError> {
    let list = cfg.decoupling_for(group)?;
    let hot = cfg.hot_loops_for(group)?;
    let mut out = decoupling::run(board, &list, &cfg.decoupling_rules)?;
    if !hot.is_empty() {
        if list.is_empty() {
            // Only the hint that the config has no entries.
            out.warnings.clear();
        }
        hot_loop::add(board, &hot, &cfg.hot_loop_rules, &mut out)?;
    }
    let entries = (&list[..], group.is_some());
    reference::add(board, cfg, entries, reference, &mut out)?;
    Ok(out)
}

/// Keep the first [`SUMMARY_ENTRIES`]; true if something was cut.
fn shorten(items: &mut Vec<J>) -> bool {
    if items.len() > SUMMARY_ENTRIES {
        items.truncate(SUMMARY_ENTRIES);
        true
    } else {
        false
    }
}

/// [`shorten`] every list in `v`, at any depth.
fn shorten_all(v: &mut J) -> bool {
    let mut cut = false;
    match v {
        J::Arr(items) => {
            cut = shorten(items);
            for i in items {
                cut |= shorten_all(i);
            }
        }
        J::Obj(m) => {
            for x in m.values_mut() {
                cut |= shorten_all(x);
            }
        }
        _ => {}
    }
    cut
}

/// Key that identifies an entry of a list for the compare.
fn identity(item: &J) -> Option<String> {
    ["name", "ref", "item"]
        .iter()
        .find_map(|k| item.get(k).and_then(J::as_str).map(|v| format!("{k}={v}")))
}

/// Percent change; `None` from 0 to non-zero.
fn percent(base: f64, now: f64) -> Option<f64> {
    if base == 0.0 {
        return (now == 0.0).then_some(0.0);
    }
    Some((now - base) / base.abs() * 100.0)
}

/// The output document: `doc` plus results, findings, detail, truncated, hint and warnings.
fn with_body(
    doc: &BTreeMap<String, J>,
    results: J,
    findings: Vec<J>,
    detail: &str,
    truncated: bool,
    warnings: &[String],
) -> J {
    let mut d = doc.clone();
    d.insert("results".to_owned(), results);
    d.insert("findings".to_owned(), J::Arr(findings));
    d.insert("detail".to_owned(), J::str(detail));
    d.insert("truncated".to_owned(), J::Bool(truncated));
    d.insert(
        "hint".to_owned(),
        if truncated {
            J::str(SUMMARY_HINT)
        } else {
            J::Null
        },
    );
    d.insert(
        "warnings".to_owned(),
        J::Arr(warnings.iter().map(|w| J::str(w)).collect()),
    );
    J::Obj(d)
}

/// `{baseline, now, delta, delta_percent, trend}` for one value (R6).
fn compared(
    base: Option<&J>,
    now: Option<&J>,
    key: &str,
    same: f64,
    dir: &dyn Fn(&str) -> Direction,
) -> J {
    let b = base.and_then(J::as_f64);
    let n = now.and_then(J::as_f64);
    let (delta, pct, trend) = match (b, n) {
        (Some(b), Some(n)) => {
            let pct = percent(b, n);
            let nearer = dir(key) == Direction::NearZero;
            let change = if nearer {
                percent(b.abs(), n.abs())
            } else {
                pct
            };
            let trend = match change {
                Some(p) if p == 0.0 || p.abs() < same => "same",
                _ => match dir(key) {
                    Direction::Lower if n < b => "better",
                    Direction::Lower => "worse",
                    Direction::Higher if n > b => "better",
                    Direction::Higher => "worse",
                    Direction::NearZero if n.abs() < b.abs() => "better",
                    Direction::NearZero => "worse",
                    Direction::None => "changed",
                },
            };
            let delta = match (base, now) {
                (Some(J::Int(x)), Some(J::Int(y))) => J::Int(y - x),
                _ => J::Num(n - b),
            };
            (delta, J::opt_num(pct), trend)
        }
        (None, Some(_)) => (J::Null, J::Null, "new"),
        _ => (J::Null, J::Null, "gone"),
    };
    J::obj([
        ("baseline", base.cloned().unwrap_or(J::Null)),
        ("now", now.cloned().unwrap_or(J::Null)),
        ("delta", delta),
        ("delta_percent", pct),
        ("trend", J::str(trend)),
    ])
}

/// Add the baseline to every number of `now` (R6). Lists of objects are matched by `name`,
/// `ref` or `item` (entries with the same key in their order), all other lists by position;
/// entries only in the baseline are appended with trend `gone`.
pub fn compare(now: &J, base: Option<&J>, same: f64, dir: &dyn Fn(&str) -> Direction) -> J {
    compare_at(now, base, "", same, dir)
}

fn compare_at(
    now: &J,
    base: Option<&J>,
    key: &str,
    same: f64,
    dir: &dyn Fn(&str) -> Direction,
) -> J {
    match now {
        J::Int(_) | J::Num(_) => compared(
            base.filter(|b| b.as_f64().is_some()),
            Some(now),
            key,
            same,
            dir,
        ),
        J::Obj(m) => J::Obj(
            m.iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        compare_at(v, base.and_then(|b| b.get(k)), k, same, dir),
                    )
                })
                .collect(),
        ),
        J::Arr(items) => {
            let mut left: Vec<&J> = match base {
                Some(J::Arr(b)) => b.iter().collect(),
                _ => Vec::new(),
            };
            let mut out: Vec<J> = items
                .iter()
                .map(|i| {
                    let id = identity(i);
                    match left.iter().position(|b| identity(b) == id) {
                        Some(k) => compare_at(i, Some(left.remove(k)), key, same, dir),
                        None => one_sided(i, true, key, same, dir),
                    }
                })
                .collect();
            out.extend(left.iter().map(|b| one_sided(b, false, key, same, dir)));
            J::Arr(out)
        }
        other => other.clone(),
    }
}

/// A list entry that is only in the new answer (`new`) or only in the baseline (`gone`).
fn one_sided(item: &J, new: bool, key: &str, same: f64, dir: &dyn Fn(&str) -> Direction) -> J {
    match item {
        J::Int(_) | J::Num(_) if new => compared(None, Some(item), key, same, dir),
        J::Int(_) | J::Num(_) => compared(Some(item), None, key, same, dir),
        J::Obj(m) => J::Obj(
            m.iter()
                .map(|(k, v)| (k.clone(), one_sided(v, new, k, same, dir)))
                .collect(),
        ),
        J::Arr(items) => J::Arr(
            items
                .iter()
                .map(|i| one_sided(i, new, key, same, dir))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Text form of a compared value: `4 -> 5 (+1, +25.0000 %, changed)`.
fn compared_text(m: &BTreeMap<String, J>) -> Option<String> {
    let trend = m.get("trend")?.as_str()?;
    if !(m.contains_key("baseline") && m.contains_key("now") && m.contains_key("delta")) {
        return None;
    }
    let v = |j: Option<&J>| match j {
        Some(J::Int(i)) => i.to_string(),
        Some(J::Num(x)) => fmt4(*x),
        _ => "-".to_owned(),
    };
    let signed = |j: Option<&J>| match j {
        Some(J::Int(i)) => format!("{i:+}"),
        Some(J::Num(x)) if *x >= 0.0 => format!("+{}", fmt4(*x)),
        Some(J::Num(x)) => fmt4(*x),
        _ => "-".to_owned(),
    };
    Some(format!(
        "{} -> {} ({}, {} %, {trend})",
        v(m.get("baseline")),
        v(m.get("now")),
        signed(m.get("delta")),
        signed(m.get("delta_percent")),
    ))
}

/// Human report: the same tree as the JSON as indented `key: value` lines.
fn text_report(doc: &J) -> String {
    let mut out = String::new();
    let s = |k: &str| doc.get(k).and_then(J::as_str).unwrap_or("-").to_owned();
    out.push_str(&format!(
        "layout {}: {} (detail {})\n",
        s("tool"),
        s("board"),
        s("detail")
    ));
    if let Some(J::Obj(c)) = doc.get("compare") {
        let b = c.get("baseline").and_then(J::as_str).unwrap_or("-");
        out.push_str(&format!("compared with {b}\n"));
    }
    match doc.get("results") {
        Some(r @ J::Arr(_)) => write_text(&mut out, &J::obj([("results", r.clone())]), 0),
        Some(r) => write_text(&mut out, r, 0),
        None => {}
    }
    match doc.get("findings") {
        Some(J::Arr(f)) if !f.is_empty() => {
            out.push_str("findings:\n");
            for x in f {
                out.push_str(&format!(
                    "  {}\n",
                    x.get("message").and_then(J::as_str).unwrap_or("-")
                ));
            }
        }
        _ => out.push_str("findings: none\n"),
    }
    if doc.get("truncated") == Some(&J::Bool(true)) {
        out.push_str(&format!(
            "lists shortened to {SUMMARY_ENTRIES} entries; {SUMMARY_HINT}\n"
        ));
    }
    if let Some(J::Arr(w)) = doc.get("warnings") {
        for x in w {
            let text = x.as_str().unwrap_or("");
            // The answer to a call without victims, not a problem.
            let kind = if text == stray::NO_VICTIMS {
                ""
            } else {
                "warning: "
            };
            out.push_str(&format!("{kind}{text}\n"));
        }
    }
    out
}

fn write_text(out: &mut String, v: &J, ind: usize) {
    let pad = "  ".repeat(ind);
    match v {
        J::Obj(m) => {
            for (k, x) in m {
                match x {
                    J::Obj(inner) if compared_text(inner).is_none() => {
                        out.push_str(&format!("{pad}{k}:\n"));
                        write_text(out, x, ind + 1);
                    }
                    J::Arr(items) if items.iter().any(|i| matches!(i, J::Obj(_))) => {
                        out.push_str(&format!("{pad}{k}:\n"));
                        for i in items {
                            let label = identity(i)
                                .map(|s| s.split_once('=').map_or(s.clone(), |p| p.1.to_owned()));
                            out.push_str(&format!("{pad}  - {}\n", label.unwrap_or_default()));
                            write_text(out, i, ind + 2);
                        }
                    }
                    _ => out.push_str(&format!("{pad}{k}: {}\n", scalar_text(x))),
                }
            }
        }
        other => out.push_str(&format!("{pad}{}\n", scalar_text(other))),
    }
}

fn scalar_text(v: &J) -> String {
    match v {
        J::Null => "-".to_owned(),
        J::Bool(b) => b.to_string(),
        J::Int(i) => i.to_string(),
        J::Num(x) => fmt4(*x),
        J::Str(s) => s.clone(),
        J::Arr(items) => items.iter().map(scalar_text).collect::<Vec<_>>().join(", "),
        J::Obj(m) => compared_text(m).unwrap_or_else(|| "{...}".to_owned()),
    }
}
