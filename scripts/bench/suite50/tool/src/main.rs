// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Benchmark tool of `scripts/bench/suite50` (see the README there).

mod compare;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Why a command stops: wrong use (exit 2 with the usage text), a failed run (exit 2), a
/// CSV file that cannot be compared (exit 1, like a failed comparison; LoHuWiKa#176).
#[derive(Debug)]
enum Failure {
    Usage {
        message: String,
        usage: &'static str,
    },
    Run(String),
    Csv(String),
}

impl Failure {
    fn usage(usage: &'static str, message: impl Into<String>) -> Self {
        Self::Usage {
            message: message.into(),
            usage,
        }
    }

    fn exit_code(&self) -> u8 {
        match self {
            Self::Csv(_) => 1,
            Self::Usage { .. } | Self::Run(_) => 2,
        }
    }
}

impl From<String> for Failure {
    fn from(e: String) -> Self {
        Self::Run(e)
    }
}

impl From<&str> for Failure {
    fn from(e: &str) -> Self {
        Self::Run(e.to_owned())
    }
}

impl From<compare::CsvError> for Failure {
    fn from(e: compare::CsvError) -> Self {
        Self::Csv(e.0)
    }
}

/// Data folder: reference runs, LTspice output, raw results. Never in the repository.
fn data_dir() -> Result<PathBuf, String> {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        var("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?
    } else {
        var("XDG_CACHE_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".cache")))
            .ok_or("neither XDG_CACHE_HOME nor HOME is set")?
    };
    Ok(base.join("lohuwika-perf"))
}

/// Class comment of a netlist: `* suite50: class=short category=rc`.
struct Meta {
    class: String,
    category: String,
}

fn meta(netlist: &Path) -> Result<Meta, String> {
    let text =
        std::fs::read_to_string(netlist).map_err(|e| format!("{}: {e}", netlist.display()))?;
    let line = text
        .lines()
        .find_map(|l| l.strip_prefix("* suite50:"))
        .ok_or_else(|| {
            format!(
                "{}: no line '* suite50: class=... category=...'",
                netlist.display()
            )
        })?;
    let get = |key: &str| {
        line.split_whitespace()
            .find_map(|w| w.strip_prefix(key))
            .map(str::to_owned)
            .ok_or_else(|| format!("{}: no {key} in the suite50 line", netlist.display()))
    };
    let m = Meta {
        class: get("class=")?,
        category: get("category=")?,
    };
    if m.class != "short" && m.class != "long" {
        return Err(format!(
            "{}: class must be short or long",
            netlist.display()
        ));
    }
    Ok(m)
}

/// Value after `"key":` in the `--timing` JSON line: a number, or `None` for `null`.
fn json_number(json: &str, key: &str) -> Result<Option<f64>, String> {
    let bad = || format!("no {key} in {json}");
    let rest = json.split_once(&format!("\"{key}\":")).ok_or_else(bad)?.1;
    let end = rest.find([',', '}']).ok_or_else(bad)?;
    match rest[..end].trim() {
        "null" => Ok(None),
        v => v.parse().map(Some).map_err(|_| bad()),
    }
}

/// One run: wall time from process start to process end and the `--timing` values.
struct Run {
    wall: f64,
    compute: f64,
    /// `None`: the system gives no peak memory (`null`, docs/api/timing.md).
    peak_rss: Option<f64>,
    samples: f64,
}

/// The `--timing` values of one run; only `peak_rss_bytes` may be `null`.
fn timing(json: &str, wall: f64) -> Result<Run, String> {
    let need = |k: &str| json_number(json, k)?.ok_or_else(|| format!("{k} is null in {json}"));
    Ok(Run {
        wall,
        compute: need("compute_s")?,
        peak_rss: json_number(json, "peak_rss_bytes")?,
        samples: need("samples")?,
    })
}

/// Memory column of `case`: MB, or "unknown" without a value (LoHuWiKa#176 R2).
fn rss_text(peak_rss: Option<f64>) -> String {
    peak_rss.map_or_else(|| "unknown".to_owned(), |b| format!("{:.0} MB", b / 1e6))
}

fn run_engine(engine: &Path, netlist: &Path, out: &Path, extra: &[&str]) -> Result<Run, String> {
    let start = Instant::now();
    let done = Command::new(engine)
        .args(["run", "--timing"])
        .args(extra)
        .arg("-o")
        .arg(out)
        .arg(netlist)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{}: {e}", engine.display()))?;
    let wall = start.elapsed().as_secs_f64();
    let err = String::from_utf8_lossy(&done.stderr);
    if !done.status.success() {
        return Err(format!("{}: {}: {err}", netlist.display(), done.status));
    }
    let json = err
        .lines()
        .rev()
        .find(|l| l.contains("\"timing\":"))
        .ok_or("no --timing line")?;
    timing(json, wall)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn stem(netlist: &Path) -> String {
    netlist
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// Tolerances of the reference run, times tighter than the default.
const REFERENCE_FACTORS: [u32; 2] = [100, 10];
/// Step limit of a reference run.
const REFERENCE_STEPS: &str = "5000000";

/// Reference run: the baseline engine with 100 times tighter tolerances. Kept in `ref/`;
/// made again when the netlist is newer.
fn reference(baseline: &Path, netlist: &Path, data: &Path) -> Result<PathBuf, String> {
    let dir = data.join("ref");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let csv = dir.join(format!("{}.csv", stem(netlist)));
    let changed = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if let (Some(a), Some(b)) = (changed(&csv), changed(netlist)) {
        if a > b {
            return Ok(csv);
        }
    }
    let text = std::fs::read_to_string(netlist).map_err(|e| e.to_string())?;
    if text.to_ascii_lowercase().contains("reltol") {
        return Err(format!(
            "{}: netlist must not set reltol",
            netlist.display()
        ));
    }
    let cir = dir.join(format!("{}.cir", stem(netlist)));
    let part = dir.join(format!("{}.part", stem(netlist)));
    let mut failed = String::new();
    // The baseline keeps all samples in memory. Where its step control ends in rounding noise
    // the tightest tolerance needs billions of steps: then the next one counts.
    for factor in REFERENCE_FACTORS {
        let tight =
            tighten(&text, factor).ok_or_else(|| format!("{}: no .end line", netlist.display()))?;
        std::fs::write(&cir, tight).map_err(|e| e.to_string())?;
        match run_engine(baseline, &cir, &part, &["--max-steps", REFERENCE_STEPS]) {
            Ok(_) => {
                if factor != REFERENCE_FACTORS[0] {
                    eprintln!("{}: reference {factor} times tighter", stem(netlist));
                }
                std::fs::rename(&part, &csv).map_err(|e| e.to_string())?;
                return Ok(csv);
            }
            Err(e) => failed = e,
        }
    }
    Err(failed)
}

/// The netlist with the tolerances of the reference run before its `.end` line (not `.ends`).
fn tighten(text: &str, factor: u32) -> Option<String> {
    let mut lines: Vec<&str> = text.lines().collect();
    let end = lines
        .iter()
        .rposition(|l| l.trim().eq_ignore_ascii_case(".end"))?;
    let f = f64::from(factor);
    let options = format!(".options reltol={:e} abstol={:e}", 1e-4 / f, 1e-8 / f);
    lines.insert(end, &options);
    Some(lines.join("\n") + "\n")
}

/// LTspice batch run: wall time, or the reason why not.
fn ltspice(netlist: &Path, data: &Path) -> Result<Option<f64>, String> {
    let Some(exe) = std::env::var_os("LTSPICE_EXE").filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let dir = data.join("ltspice").join(stem(netlist));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let cir = dir.join("case.cir");
    std::fs::copy(netlist, &cir).map_err(|e| e.to_string())?;
    let (log, raw) = (dir.join("case.log"), dir.join("case.raw"));
    for old in [&log, &raw] {
        let _ = std::fs::remove_file(old);
    }
    let start = Instant::now();
    let mut child = Command::new(&exe)
        .arg("-b")
        .arg(&cir)
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| format!("LTSPICE_EXE: {e}"))?;
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if start.elapsed() > Duration::from_secs(600) {
            let _ = child.kill();
            return Err("LTspice: no end after 600 s".into());
        }
        std::thread::sleep(Duration::from_micros(200));
    };
    let wall = start.elapsed().as_secs_f64();
    let bytes = std::fs::read(&log).unwrap_or_default();
    // The log is UTF-16 or UTF-8, depending on the version.
    let text: String = bytes
        .iter()
        .filter(|&&b| b != 0)
        .map(|&b| b as char)
        .collect();
    let bad = text.lines().find(|l| {
        let l = l.to_ascii_lowercase();
        l.contains("error") || l.contains("unknown") || l.contains("singular")
    });
    if let Some(line) = bad {
        return Err(format!("LTspice: {line}"));
    }
    if !status.success() || !raw.exists() {
        return Err(format!("LTspice: {status}, no result; log: {text}"));
    }
    Ok(Some(wall))
}

/// `case <baseline> <netlist>...`: check netlists while building the suite.
fn case(args: &[String]) -> Result<bool, Failure> {
    let [baseline, rest @ ..] = args else {
        return Err(Failure::usage(CASE_USAGE, "case needs a baseline binary"));
    };
    let (_, _, netlists) = options(rest, &[], CASE_USAGE)?;
    case_in(Path::new(baseline), netlists, &data_dir()?)
}

/// `case` with the data folder `data`.
fn case_in(baseline: &Path, netlists: &[String], data: &Path) -> Result<bool, Failure> {
    let out_dir = data.join("out");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let (mut ok, mut failed_runs) = (true, 0);
    // The other netlists still run after a failed run; a failed run gives exit 2 at the end.
    for n in netlists {
        match one_case(baseline, Path::new(n), data, &out_dir) {
            Ok(good) => ok &= good,
            Err(Failure::Csv(e)) => {
                println!("{n}: FAIL {e}");
                ok = false;
            }
            Err(Failure::Run(e) | Failure::Usage { message: e, .. }) => {
                println!("{n}: FAIL {e}");
                failed_runs += 1;
            }
        }
    }
    if failed_runs > 0 {
        return Err(Failure::Run(format!(
            "{failed_runs} of {} netlists failed to run",
            netlists.len()
        )));
    }
    Ok(ok)
}

fn one_case(baseline: &Path, netlist: &Path, data: &Path, out_dir: &Path) -> Result<bool, Failure> {
    let m = meta(netlist)?;
    let name = stem(netlist);
    let out = out_dir.join(format!("{name}.base.csv"));
    let runs: Vec<Run> = (0..5)
        .map(|_| run_engine(baseline, netlist, &out, &[]))
        .collect::<Result<_, _>>()?;
    let wall = median(runs.iter().map(|r| r.wall).collect());
    let compute = median(runs.iter().map(|r| r.compute).collect());
    let reference = reference(baseline, netlist, data)?;
    let errors = compare::compare(&out, &reference)?;
    let size = std::fs::metadata(&out).map_or(0, |f| f.len());
    let worst = errors
        .iter()
        .max_by(|a, b| a.nrms.total_cmp(&b.nrms))
        .ok_or("no signals")?;
    let peak = errors.iter().map(|e| e.peak).fold(0.0, f64::max);
    let mut problems = Vec::new();
    if m.class == "short" && wall >= 0.040 {
        problems.push("class short needs less than 40 ms wall time".to_owned());
    }
    if m.class == "long" && !(2.5..=8.0).contains(&wall) {
        problems.push("class long needs 2.5 to 8 s wall time".to_owned());
    }
    if worst.nrms > 1e-3 {
        problems.push(format!(
            "nRMS {:.2e} of {} above 1e-3",
            worst.nrms, worst.name
        ));
    }
    let lt = match ltspice(netlist, data) {
        Ok(Some(_)) => "runs",
        Ok(None) => "not checked",
        Err(e) => {
            problems.push(e);
            "FAIL"
        }
    };
    println!(
        "{name}: {} {} wall {:.1} ms, compute {:.1} ms, {} samples, {} signals, csv {:.1} MB, rss {}, worst nRMS {:.2e} ({}), peak {:.2e}, LTspice {lt}: {}",
        m.category,
        m.class,
        wall * 1e3,
        compute * 1e3,
        runs[0].samples,
        errors.len(),
        size as f64 / 1e6,
        rss_text(runs[0].peak_rss),
        worst.nrms,
        worst.name,
        peak,
        if problems.is_empty() { "OK".to_owned() } else { format!("FAIL {}", problems.join("; ")) }
    );
    Ok(problems.is_empty())
}

/// `lohuwika run` without `--timing` (the base may not know it): wall time.
fn run_plain(engine: &Path, netlist: &Path, out: &Path, extra: &[&str]) -> Result<f64, String> {
    let start = Instant::now();
    let done = Command::new(engine)
        .arg("run")
        .args(extra)
        .arg("-o")
        .arg(out)
        .arg(netlist)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{}: {e}", engine.display()))?;
    let wall = start.elapsed().as_secs_f64();
    if !done.status.success() {
        let err = String::from_utf8_lossy(&done.stderr);
        return Err(format!("{}: {}: {err}", netlist.display(), done.status));
    }
    Ok(wall)
}

/// First line where the two files differ (1-based), `None` when they are equal.
fn first_difference(a: &[u8], b: &[u8]) -> Option<usize> {
    if a == b {
        return None;
    }
    let same = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    Some(a[..same].iter().filter(|&&c| c == b'\n').count() + 1)
}

/// Options before the netlists: `--threads <n>` (passed to `lohuwika run`), `--runs <n>`.
/// Only the options in `allowed`; any other word with `--`, also among the netlists, is a
/// usage error (LoHuWiKa#176 R3).
fn options<'a>(
    args: &'a [String],
    allowed: &[&str],
    usage: &'static str,
) -> Result<(Vec<String>, usize, &'a [String]), Failure> {
    let (mut extra, mut runs, mut rest) = (Vec::new(), 5, args);
    while let [flag, more @ ..] = rest {
        if !flag.starts_with("--") {
            break;
        }
        if !allowed.contains(&flag.as_str()) {
            return Err(Failure::usage(usage, format!("unknown option {flag}")));
        }
        let [n, more @ ..] = more else {
            return Err(Failure::usage(usage, format!("{flag} needs a number")));
        };
        if flag == "--threads" {
            extra = vec!["--threads".to_owned(), n.clone()];
        } else {
            runs = n
                .parse()
                .ok()
                .filter(|&r| r > 0)
                .ok_or_else(|| Failure::usage(usage, "--runs needs a number"))?;
        }
        rest = more;
    }
    if let Some(flag) = rest.iter().find(|a| a.starts_with("--")) {
        return Err(Failure::usage(
            usage,
            format!("option {flag} after the netlists"),
        ));
    }
    Ok((extra, runs, rest))
}

/// `same <base> <new> [--threads <n>] <netlist>...`: the CSV of both binaries byte for byte
/// (LoHuWiKa#161 R1, R2).
fn same(args: &[String]) -> Result<bool, Failure> {
    let [base, new, rest @ ..] = args else {
        return Err(Failure::usage(SAME_USAGE, "same needs two binaries"));
    };
    let (extra, _, netlists) = options(rest, &["--threads"], SAME_USAGE)?;
    let extra: Vec<&str> = extra.iter().map(String::as_str).collect();
    let out = data_dir()?.join("same");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut equal = 0;
    for n in netlists {
        let netlist = Path::new(n);
        let (a, b) = (out.join("base.csv"), out.join("new.csv"));
        run_plain(Path::new(base), netlist, &a, &[])?;
        run_plain(Path::new(new), netlist, &b, &extra)?;
        let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
        match first_difference(&read(&a)?, &read(&b)?) {
            None => equal += 1,
            Some(line) => println!("{}: DIFFERENT from line {line}", stem(netlist)),
        }
    }
    println!("same: {equal} of {} equal", netlists.len());
    Ok(equal == netlists.len())
}

// LoHuWiKa#009 asks lohuwika-math for result bits that are equal on every system. This
// tool only prints speed factors with 2 digits and uses the standard library alone.
#[allow(
    clippy::disallowed_methods,
    reason = "speed report, not a simulation result"
)]
fn geometric_mean(v: &[f64]) -> f64 {
    (v.iter().map(|x| x.ln()).sum::<f64>() / v.len() as f64).exp()
}

/// `speed <base> <new> [--runs <n>] <netlist>...`: median wall time of `n` runs (default 5)
/// each, factor base / new per netlist and geometric mean per class. Fails when the long
/// class is below 2.0 or one long netlist below 0.95 (LoHuWiKa#161 R4).
fn speed(args: &[String]) -> Result<bool, Failure> {
    let [base, new, rest @ ..] = args else {
        return Err(Failure::usage(SPEED_USAGE, "speed needs two binaries"));
    };
    let (_, runs, netlists) = options(rest, &["--runs"], SPEED_USAGE)?;
    let out = data_dir()?.join("speed");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let wall = |engine: &str, netlist: &Path| -> Result<f64, String> {
        let csv = out.join("out.csv");
        let walls = (0..runs)
            .map(|_| run_plain(Path::new(engine), netlist, &csv, &[]))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(median(walls))
    };
    let mut classes: std::collections::BTreeMap<String, Vec<f64>> = Default::default();
    let mut slow = Vec::new();
    for n in netlists {
        let netlist = Path::new(n);
        let m = meta(netlist)?;
        let (b, a) = (wall(base, netlist)?, wall(new, netlist)?);
        let factor = b / a;
        println!(
            "{}: {} base {:.1} ms, new {:.1} ms, factor {factor:.2}",
            stem(netlist),
            m.class,
            b * 1e3,
            a * 1e3
        );
        if m.class == "long" && factor < 0.95 {
            slow.push(stem(netlist));
        }
        classes.entry(m.class).or_default().push(factor);
    }
    for (class, f) in &classes {
        let min = f.iter().copied().fold(f64::INFINITY, f64::min);
        println!(
            "{class}: geometric mean {:.2}, minimum {min:.2}, {} netlists",
            geometric_mean(f),
            f.len()
        );
    }
    let long = classes.get("long").map_or(0.0, |f| geometric_mean(f));
    if !slow.is_empty() {
        println!("speed: slower than 0.95: {}", slow.join(", "));
    }
    Ok(long >= 2.0 && slow.is_empty())
}

/// Usage line of each command, printed after a usage error.
const CASE_USAGE: &str = "usage: suite50 case <baseline binary> <netlist>...";
const SAME_USAGE: &str = "usage: suite50 same <base> <new> [--threads <n>] <netlist>...";
const SPEED_USAGE: &str = "usage: suite50 speed <base> <new> [--runs <n>] <netlist>...";
const ACCURACY_USAGE: &str =
    "usage: suite50 accuracy <baseline> <engine> [--same-times <old>] <netlist>...";
const COMPARE_USAGE: &str = "usage: suite50 compare <csv> <reference csv>";

const USAGE: &str = "usage: suite50 case <baseline> <netlist>... | same <base> <new> [--threads <n>] <netlist>... | speed <base> <new> [--runs <n>] <netlist>... | accuracy <baseline> <engine> [--same-times <old>] <netlist>... | compare <csv> <reference csv>";

/// Error the CSV cannot show: ten digits, relative to the amplitude of the signal.
const RESOLUTION: f64 = 1e-9;

/// `accuracy <baseline> <engine> <netlist>...`: error of both against the reference run. Per
/// signal the error of the engine may be 5 % above that of the baseline, nRMS at most 1e-3.
/// With `--same-times <old>` the old formulas are evaluated on the time points of the engine
/// (`run --at-times` of the check branch): a step that only lies elsewhere is then no error.
/// An error below [`RESOLUTION`] is below the ten digits of the CSV and counts as none.
fn accuracy(args: &[String]) -> Result<bool, Failure> {
    let [baseline, engine, rest @ ..] = args else {
        return Err(Failure::usage(
            ACCURACY_USAGE,
            "accuracy needs two binaries",
        ));
    };
    let (old, rest) = match rest {
        [flag, old, rest @ ..] if flag == "--same-times" => (Some(old), rest),
        _ => (None, rest),
    };
    let (_, _, netlists) = options(rest, &[], ACCURACY_USAGE)?;
    let data = data_dir()?;
    let dir = data.join("accuracy");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut good = true;
    for n in netlists {
        let netlist = Path::new(n);
        let name = stem(netlist);
        let reference = reference(Path::new(baseline), netlist, &data)?;
        let mut errors = Vec::new();
        let table = dir.join(format!("{name}.bin"));
        let at = table.to_string_lossy().into_owned();
        let runs = match old {
            Some(old) => {
                run_engine(Path::new(engine), netlist, &table, &["--format", "bin"])?;
                [
                    (old, "base", vec!["--at-times", &at]),
                    (engine, "new", vec![]),
                ]
            }
            None => [(baseline, "base", vec![]), (engine, "new", vec![])],
        };
        for (engine, tag, extra) in runs {
            let out = dir.join(format!("{name}.{tag}.csv"));
            run_engine(Path::new(engine), netlist, &out, &extra)?;
            errors.push(compare::compare(&out, &reference)?);
            let _ = std::fs::remove_file(&out);
        }
        let _ = std::fs::remove_file(&table);
        let ratio = |new: f64, old: f64| {
            if new <= old.max(RESOLUTION) {
                0.0
            } else {
                new / old
            }
        };
        let (mut bad, mut worst) = (0, (0.0, String::new()));
        for (old, new) in errors[0].iter().zip(&errors[1]) {
            let r = ratio(new.nrms, old.nrms).max(ratio(new.peak, old.peak));
            if r > 1.05 || new.nrms > 1e-3 {
                bad += 1;
            }
            if r > worst.0 {
                worst = (r, new.name.clone());
            }
        }
        let top = |e: &[compare::SignalError]| e.iter().map(|e| e.nrms).fold(0.0, f64::max);
        println!(
            "{name}: nRMS {:.3e} -> {:.3e}, {bad} of {} signals worse, worst ratio {:.4} {}",
            top(&errors[0]),
            top(&errors[1]),
            errors[0].len(),
            worst.0,
            worst.1
        );
        good &= bad == 0;
    }
    Ok(good)
}

/// The command in `args` (without the program name).
fn dispatch(args: &[String]) -> Result<bool, Failure> {
    match args.split_first() {
        Some((cmd, rest)) if cmd == "case" => case(rest),
        Some((cmd, rest)) if cmd == "same" => same(rest),
        Some((cmd, rest)) if cmd == "speed" => speed(rest),
        Some((cmd, [test, reference])) if cmd == "compare" => {
            let errors = compare::compare(Path::new(test), Path::new(reference))?;
            for e in errors {
                println!("{},{:e},{:e}", e.name, e.nrms, e.peak);
            }
            Ok(true)
        }
        Some((cmd, rest)) if cmd == "accuracy" => accuracy(rest),
        Some((cmd, _)) if cmd == "compare" => {
            Err(Failure::usage(COMPARE_USAGE, "compare needs two CSV files"))
        }
        _ => Err(Failure::usage(USAGE, "no command")),
    }
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match dispatch(&args) {
        Ok(true) => std::process::ExitCode::SUCCESS,
        Ok(false) => std::process::ExitCode::from(1),
        Err(e) => {
            let code = e.exit_code();
            match e {
                Failure::Usage { message, usage } => {
                    eprintln!("suite50: error: {message}");
                    eprintln!("{usage}");
                }
                Failure::Run(m) | Failure::Csv(m) => eprintln!("suite50: error: {m}"),
            }
            std::process::ExitCode::from(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_go_before_end_and_not_into_a_subcircuit() {
        let got = tighten("t\n.subckt a b\n.ends\n.end\n", 100).unwrap();
        assert_eq!(
            got,
            "t\n.subckt a b\n.ends\n.options reltol=1e-6 abstol=1e-10\n.end\n"
        );
        assert_eq!(tighten("t\n.ends\n", 100), None);
    }

    // LoHuWiKa#161 C2: one changed digit is found with its line.
    #[test]
    fn one_changed_digit_is_found() {
        let a = b"time,v(a)\n0,1.5\n1e-3,2.25\n";
        let mut b = a.to_vec();
        b[22] = b'6';
        assert_eq!(first_difference(a, a), None);
        assert_eq!(first_difference(a, &b), Some(3));
        assert_eq!(first_difference(a, &a[..20]), Some(3));
    }

    fn words(args: &[&str]) -> Vec<String> {
        args.iter().map(|&a| a.to_owned()).collect()
    }

    // LoHuWiKa#176 C4: an option the command does not use is a usage error (exit 2) with
    // its usage text, before any run; C5: the options it uses still pass.
    #[test]
    fn an_option_of_another_command_is_a_usage_error() {
        for (args, usage, flag) in [
            (
                &["same", "a", "b", "--runs", "3", "x.cir"][..],
                SAME_USAGE,
                "--runs",
            ),
            (
                &["speed", "a", "b", "--threads", "2", "x.cir"],
                SPEED_USAGE,
                "--threads",
            ),
            (&["case", "a", "--runs", "3", "x.cir"], CASE_USAGE, "--runs"),
            (
                &["accuracy", "a", "b", "--threads", "2", "x.cir"],
                ACCURACY_USAGE,
                "--threads",
            ),
        ] {
            let e = dispatch(&words(args)).unwrap_err();
            assert_eq!(e.exit_code(), 2);
            let Failure::Usage { message, usage: u } = e else {
                panic!("{args:?}: {e:?}");
            };
            assert_eq!((message, u), (format!("unknown option {flag}"), usage));
        }
        let e = dispatch(&words(&["same", "a", "b", "x.cir", "--threads", "2"])).unwrap_err();
        assert!(
            matches!(
                e,
                Failure::Usage {
                    usage: SAME_USAGE,
                    ..
                }
            ),
            "{e:?}"
        );
        let used = words(&["--threads", "2", "x.cir"]);
        let (extra, runs, rest) = options(&used, &["--threads"], SAME_USAGE).unwrap();
        assert_eq!(
            (extra, runs, rest),
            (words(&["--threads", "2"]), 5, &used[2..])
        );
        let used = words(&["--runs", "3", "x.cir"]);
        let (extra, runs, rest) = options(&used, &["--runs"], SPEED_USAGE).unwrap();
        assert_eq!((extra.len(), runs, rest), (0, 3, &used[2..]));
    }

    // LoHuWiKa#176 C3: `peak_rss_bytes` null is no error; the memory column says "unknown".
    #[test]
    fn null_peak_memory_is_unknown() {
        let line = r#"{"timing":{"compute_s":0.5,"peak_rss_bytes":null,"samples":12}}"#;
        let run = timing(line, 1.0).unwrap();
        assert_eq!((run.compute, run.peak_rss, run.samples), (0.5, None, 12.0));
        assert_eq!(rss_text(run.peak_rss), "unknown");
        let line = r#"{"timing":{"compute_s":0.5,"peak_rss_bytes":2500000,"samples":12}}"#;
        assert_eq!(rss_text(timing(line, 1.0).unwrap().peak_rss), "2 MB");
        let line = r#"{"timing":{"compute_s":null,"peak_rss_bytes":1,"samples":12}}"#;
        assert!(timing(line, 1.0).is_err());
        assert!(timing(r#"{"timing":{"samples":1}}"#, 1.0).is_err());
    }

    // LoHuWiKa#176 C1: a CSV that cannot be compared ends with exit 1, not 2.
    #[test]
    fn a_csv_error_ends_with_exit_one() {
        let e = Failure::from(compare::CsvError("x.csv: line 3: 2 cells".into()));
        assert_eq!(e.exit_code(), 1);
        assert_eq!(Failure::from("run failed".to_owned()).exit_code(), 2);
    }

    /// Data folder and fake baseline for `case`: the script writes `ref` rows for a reference
    /// run (netlist in `ref/`), else `out` rows; exit 3 when `out` is `fail`.
    #[cfg(unix)]
    fn fake_case(name: &str, reference: &str, out: &str) -> (PathBuf, PathBuf, String) {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("suite50-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("engine");
        let body = if out == "fail" {
            "echo 'engine failed' >&2\nexit 3".to_owned()
        } else {
            format!(
                "while [ \"$1\" != -o ]; do shift; done\n\
                 case \"$3\" in */ref/*) printf '{reference}' > \"$2\";; *) printf '{out}' > \"$2\";; esac\n\
                 echo '{{\"timing\":{{\"compute_s\":0.001,\"peak_rss_bytes\":null,\"samples\":3}}}}' >&2"
            )
        };
        std::fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let netlist = dir.join(format!("{name}.cir"));
        std::fs::write(&netlist, "t\n* suite50: class=long category=rc\n.end\n").unwrap();
        (dir, script, netlist.to_string_lossy().into_owned())
    }

    // LoHuWiKa#190 C1: a reference CSV with a short row ends `case` with exit 1 and names the
    // file and line; a good pair still runs to the check (class long fails on time: exit 1
    // without an error).
    #[cfg(unix)]
    #[test]
    fn case_with_a_short_reference_row_ends_with_exit_one() {
        let good = "time,v(a)\\n0,0\\n1,1\\n2,2\\n";
        let (dir, engine, netlist) = fake_case("c1ok", good, good);
        assert!(!case_in(&engine, &[netlist], &dir).unwrap());
        let short = "time,v(a)\\n0,0\\n1\\n2,2\\n";
        let (dir, engine, netlist) = fake_case("c1", short, good);
        assert!(!case_in(&engine, std::slice::from_ref(&netlist), &dir).unwrap());
        let e = one_case(&engine, Path::new(&netlist), &dir, &dir.join("out")).unwrap_err();
        assert_eq!(e.exit_code(), 1);
        let Failure::Csv(m) = e else { panic!("{e:?}") };
        let reference = dir.join("ref").join("c1.csv");
        assert_eq!(
            m,
            format!("{}: line 3: 1 cells, the header has 2", reference.display())
        );
    }

    // LoHuWiKa#190: a failed engine run in `case` stays a run error (exit 2, README), also when
    // more netlists follow.
    #[cfg(unix)]
    #[test]
    fn case_with_a_failed_run_ends_with_exit_two() {
        let (dir, engine, netlist) = fake_case("run", "", "fail");
        let e = case_in(&engine, &[netlist.clone(), netlist], &dir).unwrap_err();
        assert_eq!(e.exit_code(), 2);
        let Failure::Run(m) = e else { panic!("{e:?}") };
        assert_eq!(m, "2 of 2 netlists failed to run");
    }

    #[test]
    fn geometric_mean_of_factors() {
        assert!((geometric_mean(&[2.0, 8.0]) - 4.0).abs() < 1e-12);
    }
}
