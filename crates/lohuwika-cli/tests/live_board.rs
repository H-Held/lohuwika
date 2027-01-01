// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#113: `lohuwika live`, layout checks and a Monte Carlo analysis after every change of a
//! board (eval C1 to C9 and C11; C10 needs the event channel of eda#004). The exact rules of time
//! are tested without a clock in `src/live_cmd/`; here the program runs with real files.

mod support;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use serde_json::Value;
use support::{broken_links, cli, repo_doc, unique_temp_dir, ROOT};

/// Nothing here takes this long; a hanging program is an error, not a hanging test.
const LONG: Duration = Duration::from_secs(60);
const CHECKS: [&str; 4] = ["decoupling", "crossings", "kelvin", "stray"];

/// The board of the tests: 200 parts, two copper layers.
#[derive(Clone, Copy, Default)]
struct Layout {
    /// C5 is so many mm further away from its IC than 1.5 mm.
    c5: f64,
    /// The track of net RT goes so many mm to the side and back.
    detour: f64,
}

type Pads<'a> = &'a [(f64, f64, &'a str)];

fn part(text: &mut String, name: &str, (x, y): (f64, f64), size: &str, pads: Pads<'_>) {
    *text += &format!(
        "(footprint \"own:{name}\" (layer \"F.Cu\") (at {x} {y})\n\
         (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\"))\n"
    );
    for (k, (x, y, net)) in pads.iter().enumerate() {
        *text += &format!(
            "(pad \"{}\" smd rect (at {x} {y}) (size {size}) (layers \"F.Cu\") (net \"{net}\"))\n",
            k + 1
        );
    }
    *text += ")\n";
}

fn track(text: &mut String, net: &str, width: f64, way: &[(f64, f64)]) {
    for w in way.windows(2) {
        *text += &format!(
            "(segment (start {} {}) (end {} {}) (width {width}) (layer \"F.Cu\") (net \"{net}\"))\n",
            w[0].0, w[0].1, w[1].0, w[1].1
        );
    }
}

impl Layout {
    fn text(self) -> String {
        let mut t = String::from(
            "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))\n\
             (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n",
        );
        for k in 0..40 {
            let (x, y) = (
                15.0 + f64::from(k % 10) * 20.0,
                15.0 + f64::from(k / 10) * 15.0,
            );
            let (own, next) = (format!("S{k}"), format!("S{}", (k + 7) % 40));
            let ic = [
                (3.0, 0.0, "VCC"),
                (3.0, 2.0, "GND"),
                (-3.0, 0.0, &own),
                (-3.0, 2.0, &next),
            ];
            part(&mut t, &format!("U{}", k + 1), (x, y), "0.6 0.6", &ic);
            let far = 1.5 + if k == 4 { self.c5 } else { 0.0 };
            let cap = [(0.0, 0.0, "VCC"), (0.0, 2.0, "GND")];
            part(
                &mut t,
                &format!("C{}", k + 1),
                (x + 3.0 + far, y),
                "0.6 0.6",
                &cap,
            );
            for (net, y) in [("VCC", y), ("GND", y + 2.0)] {
                track(&mut t, net, 0.3, &[(x + 3.0, y), (x + 3.0 + far, y)]);
            }
        }
        // Shunt with its connectors and the measuring part.
        part(
            &mut t,
            "R1",
            (30.0, 100.0),
            "1.4 3.4",
            &[(-3.05, 0.0, "A"), (3.05, 0.0, "B")],
        );
        part(&mut t, "J1", (18.0, 100.0), "5 5", &[(0.0, 0.0, "A")]);
        part(&mut t, "J2", (42.0, 100.0), "5 5", &[(0.0, 0.0, "B")]);
        part(
            &mut t,
            "U41",
            (30.0, 106.0),
            "0.4 0.9",
            &[(-2.0, 0.0, "A"), (2.0, 0.0, "B")],
        );
        track(&mut t, "A", 3.0, &[(18.0, 100.0), (26.95, 100.0)]);
        track(&mut t, "B", 3.0, &[(33.05, 100.0), (42.0, 100.0)]);
        track(&mut t, "A", 0.2, &[(28.0, 100.0), (28.0, 106.0)]);
        track(&mut t, "B", 0.2, &[(32.0, 100.0), (32.0, 106.0)]);
        // Inductor and a sensitive track.
        part(
            &mut t,
            "L1",
            (80.0, 100.0),
            "2 10",
            &[(-4.0, 0.0, "SW"), (4.0, 0.0, "OUT")],
        );
        track(&mut t, "FB", 0.2, &[(90.0, 90.0), (90.0, 110.0)]);
        // The trace whose resistance the netlist gets.
        part(&mut t, "J3", (120.0, 90.0), "1 1", &[(0.0, 0.0, "RT")]);
        part(&mut t, "J4", (180.0, 90.0), "1 1", &[(0.0, 0.0, "RT")]);
        let down = 90.0 + self.detour;
        let way = [(120.0, 90.0), (120.0, down), (180.0, down), (180.0, 90.0)];
        track(&mut t, "RT", 0.5, &way);
        // 80 + 7 parts so far.
        for k in 0..113 {
            let at = (
                10.0 + f64::from(k % 40) * 5.0,
                72.0 + f64::from(k / 40) * 4.0,
            );
            let nets = [format!("S{}", k % 40), format!("S{}", (k + 13) % 40)];
            let pads = [(0.0, 0.0, nets[0].as_str()), (1.5, 0.0, nets[1].as_str())];
            part(&mut t, &format!("R{}", k + 2), at, "0.6 0.6", &pads);
        }
        t + "(gr_rect (start 0 0) (end 220 130) (stroke (width 0.05) (type solid)) (fill no) \
             (layer \"Edge.Cuts\")))\n"
    }
}

const PARAM: &str = "[[live.param]]\nelement = \"RT\"\nsource = \"dc:J3.1:J4.1\"\n";

fn config() -> String {
    let caps: String = (1..=40)
        .map(|k| format!("[[decoupling]]\ncap = \"C{k}\"\nic = \"U{k}\"\n"))
        .collect();
    let library = Path::new(ROOT).join("library/parts/generic_inductor_drum_unshielded.toml");
    let library = library.display().to_string().replace('\\', "/");
    format!(
        "{caps}{PARAM}[[kelvin]]\nname = \"shunt\"\nshunt = \"R1\"\nmeas = [\"U41.1\", \"U41.2\"]\n\
         [[sensitive]]\nnet = \"FB\"\n[[inductor]]\nref = \"L1\"\npart = \"{library}\"\n\
         ripple_a = 1.0\nf_hz = 500e3\n"
    )
}

/// 10 V, the trace and 1 ohm: the voltage over the trace. `steps`: length of a run.
fn netlist(steps: u32) -> String {
    format!(
        "* supply trace\nV1 in 0 10\nRT in out 1m\nRL out 0 1\nCL out 0 1n\n.tol c 0\n.tol r 1\n\
         .tran 1u {steps}u 0 1u\n.meas tran drop max v(in,out) from=1u to={steps}u\n\
         .check drop max=1\n.end\n"
    )
}

/// Folder with the board and its config; the helper that moves parts.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        let dir = Self(unique_temp_dir("lohuwika-live"));
        fs::create_dir_all(&dir.0).expect("folder");
        dir.write("lohuwika-layout.toml", &config());
        dir.save(Layout::default());
        dir
    }

    fn write(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        fs::write(&path, text).expect("write");
        path.to_string_lossy().into_owned()
    }

    fn board(&self) -> String {
        self.0.join("b.kicad_pcb").to_string_lossy().into_owned()
    }

    /// As editors do: a new file takes the place of the old one. So nobody sees half a board, however
    /// slow the machine is. Returns the times just before and after: the change is seen from some
    /// moment between them on, on a busy disk they are far apart.
    fn save(&self, l: Layout) -> (Instant, Instant) {
        self.save_text(&l.text())
    }

    fn save_text(&self, text: &str) -> (Instant, Instant) {
        let new = self.write("b.new", text);
        let end = Instant::now() + LONG;
        loop {
            let begin = Instant::now();
            match fs::rename(&new, self.board()) {
                Ok(()) => return (begin, Instant::now()),
                // Windows: the program reads the old one just now.
                Err(e) => assert!(Instant::now() < end, "{e}"),
            }
        }
    }

    /// Writes the bytes of the board over themselves, without cutting the file first.
    fn overwrite(&self) {
        let text = fs::read(self.board()).expect("board");
        let mut file = fs::OpenOptions::new();
        let mut file = file.write(true).open(self.board()).expect("open");
        file.write_all(&text).expect("write");
    }

    fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).expect("folder").flatten();
        let mut names: Vec<String> = entries
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The running program and its lines with their times.
struct Program {
    child: Child,
    lines: Receiver<(Instant, Value)>,
    seen: Vec<(Instant, Value)>,
}

fn spawn(board: &str, args: &[&str]) -> (Child, ChildStdout) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .args(["live", board, "--live", "stdout"])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start");
    let out = child.stdout.take().expect("standard output");
    (child, out)
}

impl Program {
    fn start(dir: &Dir, args: &[&str]) -> Self {
        let (child, out) = spawn(&dir.board(), args);
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let v = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
                if send.send((Instant::now(), v)).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            lines,
            seen: Vec::new(),
        }
    }

    /// The next line that fits, with its time. All lines before it are in `seen`.
    fn until(&mut self, fits: impl Fn(&Value) -> bool) -> (Instant, Value) {
        let end = Instant::now() + LONG;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let Ok(line) = self.lines.recv_timeout(left) else {
                let last: Vec<_> = self.seen.iter().rev().take(5).map(|l| &l.1).collect();
                panic!("line missing after {last:?}, {:?}", self.child.try_wait());
            };
            self.seen.push(line.clone());
            if fits(&line.1) {
                return line;
            }
        }
    }

    /// The last of the lines of the checks for `rev`.
    fn checked(&mut self, rev: u64) -> Instant {
        self.until(|v| v["check"] == CHECKS[3] && v["board_rev"] == rev)
            .0
    }

    /// The last statistics of `rev`.
    fn finished(&mut self, rev: u64) -> Value {
        let last =
            |v: &Value| v["kind"] == "mc_stats" && v["board_rev"] == rev && v["done"] == v["total"];
        self.until(last).1
    }

    /// No line for `time`.
    fn quiet(&mut self, time: Duration) {
        if let Ok((_, line)) = self.lines.recv_timeout(time) {
            panic!("unexpected {line}");
        }
    }

    fn of(&self, kind: &str, rev: u64) -> Vec<&Value> {
        let all = self.seen.iter().map(|l| &l.1);
        all.filter(|v| v["kind"] == kind && v["board_rev"] == rev)
            .collect()
    }

    /// C8: `board_rev` in every line, never falling.
    fn revs_rise(&self) {
        let revs: Vec<u64> = self
            .seen
            .iter()
            .map(|(_, v)| {
                v["board_rev"]
                    .as_u64()
                    .unwrap_or_else(|| panic!("no rev: {v}"))
            })
            .collect();
        assert!(revs.windows(2).all(|w| w[0] <= w[1]), "{revs:?}");
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("number: {v}"))
}

/// The changed value `key` of `name`: before and after.
fn change(line: &Value, name: &str, key: &str) -> (f64, f64) {
    let rows = line["changed"].as_array().expect("changed");
    let row = rows.iter().find(|r| r["name"] == name && r["key"] == key);
    let row = row.unwrap_or_else(|| panic!("no {name} {key} in {line}"));
    (number(&row["before"]), number(&row["after"]))
}

fn moved(mm: f64) -> Layout {
    Layout {
        c5: mm,
        ..Layout::default()
    }
}

/// C1 without its time limit, C8, and nothing is written next to the board.
#[test]
fn c1_c8_a_moved_capacitor_gives_one_line_per_check() {
    let dir = Dir::new();
    assert_eq!(moved(0.0).text().matches("(footprint").count(), 200);
    let before = dir.files();
    let mut p = Program::start(&dir, &[]);
    p.checked(0);
    let hello = &p.seen[0].1;
    assert_eq!(
        (&hello["kind"], &hello["live_version"], &hello["board_rev"]),
        (&"hello".into(), &1.into(), &0.into())
    );
    dir.save(moved(3.0));
    p.checked(1);
    for rev in [0, 1] {
        let lines = p.of("layout", rev);
        let names: Vec<&Value> = lines.iter().map(|l| &l["check"]).collect();
        assert_eq!(names, CHECKS, "{rev}");
    }
    for l in p.of("layout", 0) {
        assert_eq!(l["changed"], serde_json::json!([]));
    }
    let l = p.of("layout", 1)[0].clone();
    let (a, b) = change(&l, "C5:U5", "distance_mm");
    assert!((b - a - 3.0).abs() <= 0.05, "{a} {b}");
    assert_eq!(l["summary"]["good"], 39);
    // Only this capacitor.
    let rows = l["changed"].as_array().expect("changed");
    assert!(rows.iter().all(|r| r["name"] == "C5:U5"), "{rows:?}");
    // The shunt did not move.
    assert_eq!(p.of("layout", 1)[2]["changed"], serde_json::json!([]));
    p.revs_rise();
    assert_eq!(dir.files(), before);
    assert_eq!(
        fs::read_to_string(dir.board()).expect("board"),
        moved(3.0).text()
    );
}

/// Place of C5 to U5 in the first line of the checks for `rev`.
fn distance(p: &Program, rev: u64) -> f64 {
    change(p.of("layout", rev)[0], "C5:U5", "distance_mm").1
}

/// LoHuWiKa#398: two saves of the same size. However close they are, the last state is analysed, as
/// change 1 or 2.
#[test]
fn t398_the_last_of_two_saves_is_analysed() {
    let dir = Dir::new();
    let mut p = Program::start(&dir, &[]);
    p.checked(0);
    dir.save(moved(5.0));
    p.checked(1);
    let start = distance(&p, 1) - 5.0;
    let mut rev = 1;
    for (k, gap) in [0, 10, 100, 500].into_iter().enumerate() {
        let (first, last) = (moved(1.0 + k as f64 / 10.0), moved(2.0 + k as f64 / 10.0));
        assert_eq!(first.text().len(), last.text().len());
        dir.save(first);
        std::thread::sleep(Duration::from_millis(gap));
        dir.save(last);
        let want = start + 2.0 + k as f64 / 10.0;
        rev += 1;
        p.checked(rev);
        if (distance(&p, rev) - want).abs() > 0.05 {
            rev += 1;
            p.checked(rev);
        }
        let got = distance(&p, rev);
        assert!((got - want).abs() <= 0.05, "{gap} ms: {got} for {want}");
    }
    p.quiet(Duration::from_millis(500));
}

/// LoHuWiKa#398, the reason of the failure in CI: a program that gets no time between two saves 500 ms apart
/// sees one change. Change 1 is the last state, and there is no change 2.
#[test]
#[cfg(target_os = "linux")]
fn t398_a_program_without_time_sees_one_change() {
    let dir = Dir::new();
    let mut p = Program::start(&dir, &[]);
    p.checked(0);
    let signal = |name: &str| {
        let id = p.child.id().to_string();
        let done = Command::new("kill").args([name, &id]).status();
        assert!(done.expect("kill").success());
    };
    signal("-STOP");
    dir.save(moved(1.0));
    std::thread::sleep(Duration::from_millis(500));
    dir.save(moved(2.0));
    signal("-CONT");
    p.checked(1);
    let (before, after) = change(p.of("layout", 1)[0], "C5:U5", "distance_mm");
    assert!((after - before - 2.0).abs() <= 0.05, "{before} {after}");
    p.quiet(Duration::from_secs(1));
}

#[test]
fn chosen_checks_and_a_file_as_target() {
    let dir = Dir::new();
    let mut p = Program::start(&dir, &["--checks", "kelvin,crossings,kelvin"]);
    p.until(|v| v["check"] == "crossings");
    let names: Vec<&Value> = p.of("layout", 0).iter().map(|l| &l["check"]).collect();
    assert_eq!(names, ["kelvin", "crossings"]);

    let config = dir.write("own.toml", "");
    let file = dir.0.join("lines.jsonl");
    let target = format!("file:{}", file.display());
    let mut child = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .args(["live", &dir.board(), "--config", &config, "--live", &target])
        .stderr(Stdio::null())
        .spawn()
        .expect("start");
    let end = Instant::now() + LONG;
    let text = loop {
        let text = fs::read_to_string(&file).unwrap_or_default();
        if text.lines().count() == 2 || Instant::now() > end {
            break text;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let _ = child.kill();
    let _ = child.wait();
    // This config has no entries: only the check that needs none.
    let last: Value = serde_json::from_str(text.lines().last().expect("line")).expect("JSON");
    assert_eq!(
        (&last["kind"], &last["check"]),
        (&"layout".into(), &"crossings".into())
    );
}

/// C3, and what else is wrong before the first line.
#[test]
fn c3_wrong_command_lines() {
    let dir = Dir::new();
    let board = dir.board();
    let net = dir.write("n.cir", &netlist(10));
    let run = |args: &[&str]| {
        let r = cli(&[&["live"], args].concat());
        assert_eq!(r.out, "");
        (r.code, r.err)
    };
    let foo = (2, "error E1421: unknown live check 'foo'\n".to_owned());
    assert_eq!(run(&[&board, "--checks", "foo"]), foo);
    let list = [&board, "--live", "stdout", "--checks", "kelvin,foo"];
    assert_eq!(run(&list), foo);

    let usage = |text: &str| {
        let text = format!("lohuwika: error: {text}\nRun 'lohuwika --help' for usage.\n");
        (2, text)
    };
    let live = ["--live", "stdout"];
    for (args, want) in [
        (&["--live", "stdout"][..], "live needs a board file"),
        (&[&board], "live needs --live <target>"),
        (&[&board, &board], "more than one board given"),
        (&[&board, "--foo"], "unknown option '--foo'"),
        (&[&board, "--checks"], "option --checks needs a value"),
        (&[&board, "--config", ""], "option --config needs a value"),
        (
            &[&board, live[0], live[1], "--mc", "3"],
            "--netlist and --mc need each other",
        ),
        (
            &[&board, live[0], live[1], "--netlist", &net],
            "--netlist and --mc need each other",
        ),
        (
            &[&board, live[0], live[1], "--seed", "3"],
            "--seed needs --netlist and --mc",
        ),
        (
            &[&board, live[0], live[1], "--library", "x"],
            "--library needs --netlist and --mc",
        ),
        (
            &[&board, "--seed", "-1"],
            "--seed needs a whole number from 0 to 2^64 - 1",
        ),
        (
            &[&board, "--live", &format!("file:{board}")],
            &format!("--live: '{board}' is the board"),
        ),
        (
            &[&board, "--live", "udp:1"],
            "option --live needs stdout, file:<path> or tcp:127.0.0.1:<port>",
        ),
    ] {
        assert_eq!(run(args), usage(want), "{args:?}");
    }
    let (code, err) = run(&[&board, "--mc", "0"]);
    assert!(code == 2 && err.contains("E1061") && err.contains("--mc needs 1 to 100000 runs"));
    let (code, err) = run(&[&board, "--jobs", "0"]);
    assert!(code == 2 && err.contains("E1052") && err.contains("--jobs needs 1 or more"));

    let (code, err) = run(&["no.kicad_pcb", live[0], live[1]]);
    assert!(code == 1 && err.starts_with("error E0700: cannot read board 'no.kicad_pcb': "));
    let (code, err) = run(&[&board, live[0], live[1], "--config", "no.toml"]);
    assert!(code == 1 && err.starts_with("error E0705: cannot read config 'no.toml': "));
    assert_eq!(
        fs::read_to_string(&board).expect("board"),
        moved(0.0).text()
    );
}

/// C5, and the other entries and netlists that cannot work.
#[test]
fn c5_elements_that_are_not_in_the_netlist() {
    let dir = Dir::new();
    let run = |config: &str, netlist: &str| {
        let config = dir.write("own.toml", config);
        let net = dir.write("n.cir", netlist);
        let args = [
            "live",
            &dir.board(),
            "--live",
            "stdout",
            "--config",
            &config,
        ];
        let r = cli(&[&args[..], &["--mc", "2", "--netlist", &net]].concat());
        assert_eq!(r.out, "");
        (r.code, r.err.replace(&net, "N"))
    };
    let of = |element: &str| PARAM.replace("\"RT\"", &format!("\"{element}\""));
    let want = "error E1422: live param element 'R99' not in netlist\n";
    assert_eq!(run(&of("R99"), &netlist(10)), (1, want.to_owned()));
    for element in ["CL", "V1"] {
        let want = format!(
            "error E1423: live param element '{element}' is no resistor with a plain value, as \
             'dc:J3.1:J4.1' needs\n"
        );
        assert_eq!(run(&of(element), &netlist(10)), (1, want));
    }
    let (code, err) = run(PARAM, &netlist(10).replace("RL out 0 1\n", "RL out\n"));
    assert!(code == 1 && err.starts_with("N:4: error"), "{err}");
    let no_run = "* op\nV1 in 0 1\nRT in 0 1\n.op\n.end\n";
    let want = "N: error E1063: --mc and --wc needs a .tran analysis\n";
    assert_eq!(run(PARAM, no_run), (1, want.to_owned()));
    let r = cli(&[
        "live",
        &dir.board(),
        "--live",
        "stdout",
        "--mc",
        "2",
        "--netlist",
        "no.cir",
    ]);
    assert_eq!(
        (r.code, r.err.as_str()),
        (1, "lohuwika: error: cannot read 'no.cir'\n")
    );
}

/// C4: the longer trace has a larger resistance and voltage drop; C7: a single move completes.
#[test]
fn c4_c7_a_longer_trace_has_a_larger_drop() {
    let dir = Dir::new();
    let net = dir.write("n.cir", &netlist(20));
    let args = [
        "--netlist",
        &net,
        "--mc",
        "100",
        "--seed",
        "3",
        "--checks",
        "kelvin",
    ];
    let mut p = Program::start(&dir, &args);
    let mut drops = Vec::new();
    for (rev, detour) in [(0, 0.0), (1, 20.0)] {
        if rev > 0 {
            dir.save(Layout {
                detour,
                ..Layout::default()
            });
        }
        let last = p.finished(rev);
        assert_eq!((&last["done"], &last["total"]), (&100.into(), &100.into()));
        assert_eq!(p.of("mc_run", rev).len(), 100);
        let params = p.of("params", rev);
        assert_eq!(params.len(), 1);
        let row = &params[0]["params"][0];
        assert_eq!(
            (&row["element"], &row["source"]),
            (&"rt".into(), &"dc:J3.1:J4.1".into())
        );
        let r = number(&row["value"]);
        // About 119 and 199 squares of 35 um copper.
        let squares = r * 5.96e7 * 35e-6;
        let want = 118.0 + 4.0 * detour;
        assert!((squares / want - 1.0).abs() < 0.03, "{squares} {want}");
        let mean = number(&last["meas"]["drop"]["mean"]);
        assert!(
            (mean / (10.0 * r / (1.0 + r)) - 1.0).abs() < 0.01,
            "{mean} {r}"
        );
        drops.push(mean);
    }
    assert!(drops[1] > 1.5 * drops[0], "{drops:?}");
    // The runs of both states have the same random numbers.
    let value = |rev, run: u64| {
        let lines = p.of("mc_run", rev);
        let line = lines.iter().find(|l| l["run"] == run);
        number(&line.unwrap_or_else(|| panic!("no run {run} of {rev}"))["values"]["rl"])
    };
    // TC-373-1: the runs end in any order, so a run is found by its number.
    for run in 1..=100_u64 {
        assert_eq!(value(0, run).to_bits(), value(1, run).to_bits(), "{run}");
    }
    assert_ne!(value(0, 1).to_bits(), value(0, 2).to_bits());
    p.revs_rise();
}

/// Without a way on the copper the element keeps the value of the netlist, and the line says so.
#[test]
fn a_trace_that_is_not_routed_keeps_the_netlist_value() {
    let dir = Dir::new();
    let net = dir.write("n.cir", &netlist(20));
    let text = Layout::default().text();
    let open: String = text
        .lines()
        .filter(|l| !(l.starts_with("(segment") && l.contains("\"RT\"")))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_ne!(open, text);
    dir.save_text(&open);
    let args = ["--netlist", &net, "--mc", "5", "--checks", "kelvin"];
    let mut p = Program::start(&dir, &args);
    let mean = number(&p.finished(0)["meas"]["drop"]["mean"]);
    let row = &p.of("params", 0)[0]["params"][0];
    assert_eq!(
        (&row["value"], &row["code"]),
        (&Value::Null, &"E0900".into())
    );
    assert_eq!(row["text"], "no path from source 'J3.1' to any sink");
    assert_eq!(number(&row["netlist_value"]), 1e-3);
    assert!((mean / (10.0 * 1e-3 / 1.001) - 1.0).abs() < 0.02, "{mean}");
}

/// LoHuWiKa#373 R1: the inductance of a loop as the value of an element is that of the tool
/// `loops`. Without tracks and with a width above the size of the loop there is none: E1424, and
/// the element keeps the value of the netlist.
#[test]
fn t373_a_loop_gives_the_value_of_an_inductor() {
    let dir = Dir::new();
    let part = "[[live.param]]\nelement = \"LT\"\nsource = \"loop:sup\"\n\
                [[loop]]\nname = \"sup\"\npads = [\"C1.1\", \"U1.1\", \"U1.2\", \"C1.2\"]\n";
    let base = config().replace(PARAM, "");
    dir.write("lohuwika-layout.toml", &(base.clone() + part));
    let net = netlist(20).replace("RT in out 1m", "LT in out 5n");
    let net = dir.write("n.cir", &(net.replace(".tol r 1", ".tol r 1\n.tol l 0")));
    let args = ["--netlist", &net, "--mc", "2", "--checks", "kelvin"];
    let row = |p: &mut Program| {
        p.finished(0);
        p.of("params", 0)[0]["params"][0].clone()
    };
    let found = row(&mut Program::start(&dir, &args));
    let tool = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .args(["layout", "loops", &dir.board(), "--json"])
        .output()
        .expect("loops");
    let tool: Value = serde_json::from_slice(&tool.stdout).expect("JSON");
    let want = number(&tool["results"][0]["routed"]["L_nH"]) * 1e-9;
    assert_eq!(
        (&found["element"], &found["source"]),
        (&"lt".into(), &"loop:sup".into())
    );
    assert_eq!(number(&found["value"]).to_bits(), want.to_bits());
    assert!(want > 1e-10 && want < 1e-7, "{want}");
    assert_eq!(found["code"], Value::Null);

    let text = Layout::default().text();
    let bare = text.lines().filter(|l| !l.starts_with("(segment"));
    dir.save_text(&bare.map(|l| format!("{l}\n")).collect::<String>());
    let wide = format!("{base}{part}default_width_mm = 1000\n");
    dir.write("lohuwika-layout.toml", &wide);
    let found = row(&mut Program::start(&dir, &args));
    assert_eq!(
        (&found["value"], &found["code"]),
        (&Value::Null, &"E1424".into())
    );
    assert_eq!(found["text"], "loop 'sup' is smaller than its track");
    assert_eq!(number(&found["netlist_value"]), 5e-9);
}

/// A part of the library as the load; without the library it is an error at the start.
#[test]
fn parts_of_a_library_in_the_netlist() {
    let dir = Dir::new();
    let part = "XRL out 0 generic_resistor resistance=1";
    let net = dir.write("n.cir", &netlist(20).replace("RL out 0 1", part));
    let library = format!("{ROOT}/library");
    let args = ["--netlist", &net, "--mc", "3", "--checks", "kelvin"];
    let mut p = Program::start(&dir, &[&args[..], &["--library", &library]].concat());
    let last = p.finished(0);
    let r = number(&p.of("params", 0)[0]["params"][0]["value"]);
    let mean = number(&last["meas"]["drop"]["mean"]);
    assert!(
        (mean / (10.0 * r / (1.0 + r)) - 1.0).abs() < 0.03,
        "{mean} {r}"
    );
    let (mut child, _) = spawn(&dir.board(), &args);
    let (code, err) = ended(&mut child);
    assert!(
        code == 1 && err.contains("xrl: subcircuit not defined"),
        "{err}"
    );
}

/// Keeps the board from being read until the guard is dropped.
#[cfg(windows)]
struct Locked(#[allow(dead_code)] fs::File);
#[cfg(not(windows))]
struct Locked(PathBuf);

#[cfg(windows)]
fn lock(dir: &Dir) -> Locked {
    use std::os::windows::fs::OpenOptionsExt;
    let open = || {
        let mut o = fs::OpenOptions::new();
        o.read(true).write(true).share_mode(0).open(dir.board())
    };
    let end = Instant::now() + LONG;
    loop {
        match open() {
            Ok(f) => return Locked(f),
            // The program reads it just now.
            Err(e) => assert!(Instant::now() < end, "{e}"),
        }
    }
}

/// Unix has no lock that keeps others from reading, and `chmod` does not stop root: the file is
/// away.
#[cfg(not(windows))]
fn lock(dir: &Dir) -> Locked {
    let board = PathBuf::from(dir.board());
    fs::rename(&board, board.with_extension("away")).expect("rename");
    Locked(board)
}

#[cfg(not(windows))]
impl Drop for Locked {
    fn drop(&mut self) {
        fs::rename(self.0.with_extension("away"), &self.0).expect("rename");
    }
}

#[test]
fn a_reader_of_the_port_gets_the_lines() {
    let dir = Dir::new();
    let mut child = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .args(["live", &dir.board(), "--live", "tcp:127.0.0.1:0"])
        .stderr(Stdio::piped())
        .spawn()
        .expect("start");
    let mut err = BufReader::new(child.stderr.take().expect("standard error"));
    let mut notice = String::new();
    err.read_line(&mut notice).expect("notice");
    let port = notice.trim().strip_prefix("notice: live port ");
    let port: u16 = port.expect("port").parse().expect("number");
    let stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream.set_read_timeout(Some(LONG)).expect("timeout");
    let mut lines = BufReader::new(stream).lines();
    let mut next = || -> Value {
        let line = lines.next().expect("line").expect("text");
        serde_json::from_str(&line).expect("JSON")
    };
    assert_eq!(next()["kind"], "hello");
    let first = [next(), next(), next(), next()];
    assert_eq!(first.each_ref().map(|l| &l["check"]), CHECKS);
    dir.save(moved(1.0));
    let line = next();
    assert_eq!(
        (&line["board_rev"], &line["check"]),
        (&1.into(), &CHECKS[0].into())
    );
    let _ = child.kill();
    let _ = child.wait();
}

/// What a view does with the lines: only the newest state counts.
#[derive(Default)]
struct View {
    rev: u64,
    layout: Vec<Value>,
}

impl View {
    fn take(&mut self, line: &Value) {
        let rev = line["board_rev"].as_u64().expect("board_rev");
        if rev < self.rev {
            return;
        }
        if rev > self.rev {
            self.rev = rev;
            self.layout.clear();
        }
        if line["kind"] == "layout" {
            self.layout.push(line.clone());
        }
    }
}

#[test]
fn c11_a_view_ignores_older_states() {
    let line = |rev: u64, good: u64| {
        serde_json::json!({"kind": "layout", "board_rev": rev, "check": "decoupling",
                           "summary": {"good": good}, "changed": []})
    };
    let mut view = View::default();
    view.take(&line(3, 7));
    assert_eq!((view.rev, view.layout.len()), (3, 1));
    view.take(&line(4, 9));
    let newest = view.layout.clone();
    view.take(&line(3, 8));
    assert_eq!((view.rev, &view.layout), (4, &newest));
    assert_eq!(view.layout, [line(4, 9)]);
}

/// Ctrl+C in this process: exit 0, also while a long analysis runs.
#[test]
fn ctrl_c_ends_the_program() {
    #[derive(Clone, Default)]
    struct Shared(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl Write for Shared {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().expect("lock").extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let dir = Dir::new();
    let net = dir.write("n.cir", &netlist(2000));
    let args = [
        "live",
        &dir.board(),
        "--live",
        "stdout",
        "--jobs",
        "1",
        "--netlist",
        &net,
        "--mc",
        "100000",
    ];
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let out = Shared::default();
    let thread = {
        let mut out = out.clone();
        std::thread::spawn(move || lohuwika_cli::run(&args, &mut out, &mut std::io::sink()))
    };
    let text = || String::from_utf8_lossy(&out.0.lock().expect("lock")).into_owned();
    let end = Instant::now() + LONG;
    while !text().contains("\"mc_run\"") {
        assert!(Instant::now() < end && !thread.is_finished(), "{}", text());
        std::thread::sleep(Duration::from_millis(10));
    }
    lohuwika_cli::request_stop();
    while !thread.is_finished() {
        assert!(Instant::now() < end, "still running");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(thread.join().expect("thread"), 0);
    // Whole lines only, and the analysis was not complete. TC-373-2: the last statistics count,
    // the last line of all can be a run without `done` and `total`.
    let text = text();
    let lines = text.lines();
    let lines: Vec<Value> = lines
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .collect();
    let of = |kind: &str| lines.iter().filter(|l| l["kind"] == kind).count() as u64;
    if let Some(last) = lines.iter().rev().find(|l| l["kind"] == "mc_stats") {
        assert_eq!(last["total"], 100_000);
        let done = last["done"].as_u64().expect("done");
        assert!(done < 100_000 && done <= of("mc_run"), "{last}");
    }
    assert!((1..100_000).contains(&of("mc_run")));
}

/// The real signal to the real program.
#[cfg(unix)]
#[test]
fn a_real_interrupt_ends_with_exit_0() {
    let dir = Dir::new();
    let mut p = Program::start(&dir, &[]);
    p.checked(0);
    let id = p.child.id().to_string();
    let sent = Command::new("kill").args(["-INT", &id]).status();
    assert!(sent.expect("kill").success());
    assert_eq!(ended(&mut p.child).0, 0);
}

/// Exit code and standard error of a program that must end by itself.
fn ended(child: &mut Child) -> (i32, String) {
    let end = Instant::now() + LONG;
    let status = loop {
        if let Some(s) = child.try_wait().expect("wait") {
            break s;
        }
        if Instant::now() > end {
            let _ = child.kill();
            panic!("still running");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let mut err = String::new();
    if let Some(mut e) = child.stderr.take() {
        e.read_to_string(&mut err).expect("standard error");
    }
    (status.code().unwrap_or(-1), err)
}

/// A reader that goes away, in the middle of an analysis: the program ends without a message.
#[test]
fn a_closed_output_ends_the_program() {
    let dir = Dir::new();
    let net = dir.write("n.cir", &netlist(2000));
    let args = [
        "--netlist",
        &net,
        "--mc",
        "100000",
        "--seed",
        "1",
        "--jobs",
        "1",
    ];
    let (mut child, out) = spawn(&dir.board(), &args);
    let mut out = BufReader::new(out);
    let mut line = String::new();
    while !line.contains("\"mc_run\"") {
        line.clear();
        assert_ne!(out.read_line(&mut line).expect("line"), 0);
    }
    drop(out);
    assert_eq!(ended(&mut child), (0, String::new()));
}

#[test]
fn the_page_names_every_line_and_code() {
    let (doc, base) = repo_doc("docs/api/live.md");
    for word in [
        "board_rev",
        "E1420",
        "E1421",
        "E1422",
        "E1423",
        "E1424",
        "`layout`",
        "`params`",
        "`error`",
        "[[live.param]]",
        "300 ms",
    ] {
        assert!(doc.contains(word), "{word}");
    }
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
}

mod speed_medium {
    use super::*;

    fn median(mut v: Vec<f64>) -> f64 {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    }

    /// C2: neither the same content nor a new time of the file is a change.
    #[test]
    fn c2_the_same_content_gives_no_lines() {
        let dir = Dir::new();
        let mut p = Program::start(&dir, &[]);
        p.checked(0);
        for _ in 0..2 {
            dir.overwrite();
            p.quiet(Duration::from_millis(700));
            dir.save(Layout::default());
            p.quiet(Duration::from_millis(700));
        }
        // It still watches.
        dir.save(moved(1.0));
        p.checked(1);
    }

    /// C9: the file is locked for at least 500 ms after a save.
    #[test]
    fn c9_a_locked_board_is_an_error_line() {
        let dir = Dir::new();
        let mut p = Program::start(&dir, &["--checks", "decoupling"]);
        p.until(|v| v["check"] == "decoupling");
        let locked = lock(&dir);
        let begin = Instant::now();
        let (_, line) = p.until(|v| v["kind"] == "error");
        assert_eq!(
            (&line["board_rev"], &line["code"], &line["text"]),
            (
                &1.into(),
                &"E1420".into(),
                &"cannot read board after save".into()
            )
        );
        assert!(line["reason"].is_string());
        std::thread::sleep(Duration::from_millis(500).saturating_sub(begin.elapsed()));
        // One line, not one per look.
        p.quiet(Duration::from_millis(200));
        drop(locked);
        dir.save(moved(3.0));
        let (_, line) = p.until(|v| v["kind"] == "layout" && v["summary"]["good"] == 39);
        assert_eq!(change(&line, "C5:U5", "distance_mm"), (1.5, 4.5));

        // Half a file that stays: the same line with the reason.
        let text = moved(0.0).text();
        dir.save_text(&text[..text.len() / 2]);
        let (_, line) = p.until(|v| v["kind"] == "error");
        assert_eq!(line["code"], "E1420");
        let reason = line["reason"].as_str().expect("reason");
        assert!(reason.starts_with("error E0701: "), "{reason}");
        // A part of the config is gone: its own code, and it goes on.
        dir.save_text(&text.replace("\"C7\"", "\"C700\""));
        let (_, line) = p.until(|v| v["kind"] == "error");
        assert_eq!(
            (&line["code"], &line["text"]),
            (&"E0703".into(), &"unknown ref 'C7'".into())
        );
        dir.save(moved(0.0));
        let (_, line) = p.until(|v| v["kind"] == "layout");
        assert_eq!(change(&line, "C5:U5", "distance_mm"), (4.5, 1.5));
        p.revs_rise();
    }

    /// The limit of C1 and R2: all checks of a board with 200 parts within 1 s after the save.
    /// Median of 5: the machine may be busy for a moment.
    #[test]
    fn c1_the_lines_come_within_1_s() {
        let dir = Dir::new();
        let mut p = Program::start(&dir, &[]);
        p.checked(0);
        let mut times = Vec::new();
        for rev in 1..=5_u32 {
            let (saved, _) = dir.save(moved(f64::from(rev)));
            let last = p.checked(u64::from(rev));
            times.push(last.duration_since(saved).as_secs_f64());
        }
        println!("save to last check, s: {times:.3?}");
        // The debounce alone takes 0.3 s: less would be a wrong measurement.
        assert!(times.iter().all(|t| *t >= 0.29), "{times:?}");
        assert!(median(times.clone()) <= 1.0, "{times:?}");
    }

    /// C6: a second move 500 ms after the first one; the first analysis would run for seconds. The second save
    /// waits for the checks of the first: a program that gets no time takes both as one change (LoHuWiKa#398).
    #[test]
    fn c6_a_second_move_cancels_the_first_analysis() {
        let dir = Dir::new();
        let net = dir.write("n.cir", &netlist(4000));
        let args = [
            "--netlist",
            &net,
            "--mc",
            "3000",
            "--seed",
            "3",
            "--jobs",
            "2",
        ];
        let mut p = Program::start(&dir, &args);
        p.checked(0);
        dir.save(moved(1.0));
        let first = Instant::now();
        p.checked(1);
        std::thread::sleep(Duration::from_millis(500).saturating_sub(first.elapsed()));
        dir.save(moved(2.0));
        p.checked(2);
        let begin = Instant::now();
        let last = p.finished(2);
        let time = begin.elapsed().as_secs_f64();
        println!("one analysis, s: {time:.3}");
        assert_eq!(last["done"], 3000);
        assert_eq!(p.of("mc_run", 2).len(), 3000);
        // No state before it came to its end.
        for rev in [0, 1] {
            let stats = p.of("mc_stats", rev);
            assert!(stats.iter().all(|s| s["done"] != s["total"]), "{rev}");
        }
        p.revs_rise();
        p.quiet(Duration::from_millis(300));
    }

    /// The limit of C6 and R4: from the save to the last line of the state before, 200 ms. The
    /// old analysis is in full swing, and the new checks prove that it has ended. Median of 5.
    #[test]
    fn c6_old_lines_stop_within_200_ms() {
        let dir = Dir::new();
        let net = dir.write("n.cir", &netlist(400));
        let args = [
            "--netlist",
            &net,
            "--mc",
            "100000",
            "--seed",
            "3",
            "--jobs",
            "2",
        ];
        let mut p = Program::start(&dir, &args);
        let (mut stops, mut checks, mut running) = (Vec::new(), Vec::new(), 0);
        for rev in 0..5_u32 {
            let old = u64::from(rev);
            p.until(|v| v["kind"] == "mc_run" && v["board_rev"] == old);
            std::thread::sleep(Duration::from_millis(300));
            let (begin, saved) = dir.save(moved(f64::from(rev) + 1.0));
            let new = p.checked(old + 1);
            let last = p.seen.iter().rev().find(|(_, v)| v["board_rev"] == old);
            let last = last.expect("old line").0;
            running += usize::from(last > begin);
            stops.push(last.saturating_duration_since(saved).as_secs_f64());
            checks.push(new.duration_since(begin).as_secs_f64());
        }
        println!("save to last old line, s: {stops:.3?}; to new checks: {checks:.3?}");
        // The lines did come until the save.
        assert!(running >= 3, "{running} {stops:?}");
        assert!(median(stops.clone()) <= 0.2, "{stops:?}");
        assert!(median(checks.clone()) <= 1.0, "{checks:?}");
        p.revs_rise();
    }
}

/// LoHuWiKa#366 C1, C2: `.tol` of a part parameter, as with `run --mc`; without a library E1062.
#[test]
fn t366_tolerance_of_a_part_parameter() {
    let dir = Dir::new();
    let part = "XRL out 0 generic_resistor resistance=1\n.tol xrl.resistance 10";
    let net = dir.write("n.cir", &netlist(20).replace("RL out 0 1", part));
    let library = format!("{ROOT}/library");
    let args = ["--netlist", &net, "--mc", "2", "--checks", "kelvin"];
    let mut p = Program::start(&dir, &[&args[..], &["--library", &library]].concat());
    let last = p.finished(0);
    let drop = &last["meas"]["drop"];
    assert!(
        number(&drop["max"]) > number(&drop["min"]),
        "no spread: {last}"
    );

    let net = dir.write(
        "plain.cir",
        &netlist(20).replace(".tol c 0", ".tol xrl.resistance 10"),
    );
    let args = ["--netlist", &net, "--mc", "2", "--checks", "kelvin"];
    let (mut child, _) = spawn(&dir.board(), &args);
    let (code, err) = ended(&mut child);
    let want = "error E1062: .tol: 'xrl.resistance' needs a part library: give --library <dir>\n";
    assert!(code == 1 && err.ends_with(want), "{code} {err}");
}

/// LoHuWiKa#366 C3, C4: warnings of the import come once at the start.
#[test]
fn t366_warnings_of_the_import() {
    let dir = Dir::new();
    for (source, count) in [("V1 in 0 dc 10 ac 1", 1), ("V1 in 0 10", 0)] {
        let net = dir.write("n.cir", &netlist(10).replace("V1 in 0 10", source));
        let args = [
            "--netlist",
            &net,
            "--mc",
            "3",
            "--seed",
            "1",
            "--checks",
            "kelvin",
        ];
        let mut p = Program::start(&dir, &args);
        p.finished(0);
        // A second state does not repeat it.
        dir.save(moved(if count == 0 { 0.1 } else { 0.2 }));
        p.finished(1);
        p.child.kill().expect("kill");
        let (_, err) = ended(&mut p.child);
        let warnings: Vec<&str> = err.lines().filter(|l| l.contains("warning")).collect();
        assert_eq!(warnings.len(), count, "{err}");
        let text = "warning: v1: ac specification ignored (transient only)";
        assert!(warnings.iter().all(|w| w.ends_with(text)), "{err}");
    }
}
