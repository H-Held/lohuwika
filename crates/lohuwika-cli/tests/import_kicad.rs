// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#242: `lohuwika import kicad`. The projects in `data/kicad` are own work, made for
//! this test (see `data/kicad/README.md`).

use crate::support;

use std::fs;
use std::path::{Path, PathBuf};

use lohuwika_layout::sha256;
use lohuwika_spice::kicad;
use support::{broken_links, cli, repo_doc, unique_temp_dir, Run, Table, ROOT};

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/kicad")
        .join(name)
}

fn example() -> PathBuf {
    Path::new(ROOT).join("examples/kicad-rc")
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).expect("test data")
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// A copy of project folder `from` in its own temporary folder, removed on drop.
struct Copy {
    dir: PathBuf,
}

impl Copy {
    fn of(from: &Path) -> Copy {
        let dir = unique_temp_dir("lohuwika-kicad-test");
        fs::create_dir_all(&dir).expect("temp folder");
        for e in fs::read_dir(from).expect("project").flatten() {
            fs::copy(e.path(), dir.join(e.file_name())).expect("copy");
        }
        Copy { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn write(&self, name: &str, text: &str) -> String {
        fs::write(self.path(name), text).expect("write");
        s(&self.path(name))
    }

    /// Replace `from` (must be there) by `to` in file `name`.
    fn edit(&self, name: &str, from: &str, to: &str) {
        let t = text(&self.path(name));
        assert!(t.contains(from), "{from} not in {name}");
        self.write(name, &t.replacen(from, to, 1));
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Lines of the netlist between title and `.end`.
fn lines(netlist: &str) -> Vec<&str> {
    let all: Vec<&str> = netlist.lines().collect();
    assert_eq!(all.last(), Some(&".end"), "{netlist}");
    all[1..all.len() - 1].to_vec()
}

fn first_line(r: &Run) -> &str {
    r.err.lines().next().unwrap_or("")
}

fn import(args: &[&str]) -> Run {
    cli(&[&["import", "kicad"], args].concat())
}

/// Nets as lines `name<TAB>ref.pin ...`, the form of the reference lists.
fn net_lines(nets: &[kicad::Net]) -> Vec<String> {
    let mut v: Vec<String> = nets
        .iter()
        .map(|n| {
            let pins: Vec<String> = n.pins.iter().map(|(r, p)| format!("{r}.{p}")).collect();
            format!("{}\t{}", n.name, pins.join(" "))
        })
        .collect();
    v.sort();
    v
}

fn reference_list(path: &Path) -> Vec<String> {
    text(path)
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

#[test]
fn c2_hierarchy_units_bus_rotation_equal_kicad() {
    let nets = kicad::nets(&data("hier/hier.kicad_sch")).expect("nets");
    assert_eq!(net_lines(&nets), reference_list(&data("hier/hier.nets")));
}

/// Every project with a reference list `<name>.nets`: wires, crossings and junctions, power
/// symbols, label names, orientations, name choice across sheets.
#[test]
fn c2_c3_every_reference_list_equals_kicad() {
    let mut seen = Vec::new();
    for dir in std::fs::read_dir(data("")).expect("data").flatten() {
        if !dir.path().is_dir() {
            continue;
        }
        for f in std::fs::read_dir(dir.path()).expect("project").flatten() {
            let p = f.path();
            if p.extension().is_some_and(|e| e == "nets") {
                let nets = kicad::nets(&p.with_extension("kicad_sch")).expect("nets");
                assert_eq!(net_lines(&nets), reference_list(&p), "{}", p.display());
                seen.push(dir.file_name().to_string_lossy().into_owned());
            }
        }
    }
    seen.sort();
    assert_eq!(
        seen,
        [
            "hier",
            "names-local",
            "names-parent",
            "orientation",
            "power-names",
            "wires"
        ]
    );
}

#[test]
fn c1_r8_example_runs_like_the_hand_written_netlist() {
    let c = Copy::of(&example());
    let out = s(&c.path("imported.cir"));
    let r = import(&[&s(&c.path("rc.kicad_pro")), "-o", &out]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
    let want = [
        "C1 /out 0 1u",
        "R1 /out /in 1k",
        "V1 /in 0 PULSE(0 5 0 1u 1u 2.5m 5m)",
        ".tran 10u 5m",
        ".meas tran vout_half find v(/out) at=2.5m",
        ".meas tran vout_end find v(/out) at=5m",
        ".check vout_half min=4.58 max=4.60",
        ".check vout_end min=0.37 max=0.38",
    ];
    assert_eq!(lines(&text(&c.path("imported.cir"))), want);
    let run = |netlist: &str, csv: &str| {
        let csv = s(&c.path(csv));
        let r = cli(&["run", netlist, "-o", &csv]);
        assert_eq!(r.code, 0, "{}", r.err);
        Table::parse(&text(Path::new(&csv)))
    };
    let imported = run(&out, "imported.csv");
    let hand = run(&s(&c.path("circuit.cir")), "hand.csv");
    let mut nodes: Vec<&String> = hand.names.iter().filter(|n| n.starts_with("v(")).collect();
    nodes.sort();
    assert_eq!(nodes, ["v(/in)", "v(/out)"]);
    assert_eq!(imported.col("time"), hand.col("time"));
    for n in nodes {
        for (a, b) in imported.col(n).iter().zip(hand.col(n)) {
            assert!((a - b).abs() <= 1e-9 * a.abs().max(b.abs()), "{n}: {a} {b}");
        }
    }
}

#[test]
fn c3_crossing_wires_without_junction_are_two_nets() {
    let nets = kicad::nets(&data("wires/conn.kicad_sch")).expect("nets");
    let net_of = |r: &str, p: &str| {
        nets.iter()
            .position(|n| n.pins.contains(&(r.to_owned(), p.to_owned())))
            .expect("pin on a net")
    };
    // R3 and R4: crossing, no junction. R5 and R6: crossing with a junction. R1 and R2: a
    // wire ends on another one, no junction.
    assert_ne!(net_of("R3", "1"), net_of("R4", "1"));
    assert_ne!(net_of("R1", "1"), net_of("R2", "1"));
    assert_eq!(net_of("R5", "1"), net_of("R6", "1"));
}

/// Project file with `[kicad.parts]` for the models project.
fn parts(c: &Copy, entries: &str) {
    c.write(
        "models.lohuwika.toml",
        &format!("netlist = \"x.cir\"\n\n[kicad.parts]\n{entries}"),
    );
}

const U1_PART: &str = "U1 = { part = \"generic_amp\", pins = [\"2\", \"1\"], gain = 10 }\n";

#[test]
fn c4_project_file_before_sim_fields_before_value() {
    let c = Copy::of(&data("models"));
    let project = s(&c.path("models.kicad_pro"));
    let r1 = |r: &Run| -> String {
        assert_eq!(r.code, 0, "{}", r.err);
        let l = lines(&r.out);
        l.iter()
            .find(|l| l.contains("R1 "))
            .map(|l| (*l).to_owned())
            .unwrap_or_default()
    };
    parts(&c, &format!("R1 = \"generic_resistor\"\n{U1_PART}"));
    let r = import(&[&project]);
    assert_eq!(r1(&r), "XR1 /out /in generic_resistor");
    assert!(
        lines(&r.out).contains(&"XU1 /amp_out /out generic_amp gain=10"),
        "{}",
        r.out
    );
    parts(&c, U1_PART);
    assert_eq!(r1(&import(&[&project])), "R1 /out /in 2k");
    c.edit(
        "models.kicad_sch",
        "\"Sim.Params\" \"r=2k\"",
        "\"Note\" \"r=2k\"",
    );
    c.edit(
        "models.kicad_sch",
        "\"Sim.Device\" \"R\"",
        "\"Note 2\" \"R\"",
    );
    assert_eq!(r1(&import(&[&project])), "R1 /out /in 1k");
}

#[test]
fn c5_project_file_names_a_symbol_that_is_not_there() {
    let c = Copy::of(&data("models"));
    parts(&c, &format!("{U1_PART}R99 = \"generic_resistor\"\n"));
    let out = c.path("out.cir");
    let r = import(&[&s(&c.path("models.kicad_pro")), "-o", &s(&out)]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (
            1,
            "",
            "error E1493: [kicad.parts]: no symbol 'R99' in the schematic\n"
        )
    );
    assert!(!out.exists());
}

#[test]
fn c6_ic_without_a_model() {
    let c = Copy::of(&data("models"));
    let out = c.path("out.cir");
    let r = import(&[&s(&c.path("models.kicad_sch")), "-o", &s(&out)]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (1, "", "error E1491: 1 symbol without a model: U1 (AMP1)\n")
    );
    assert!(!out.exists());
}

/// Field `Sim.Enable` = 0 at U1 (KiCad 10 turns it into "exclude from simulation" when it
/// saves, older files still have it).
fn sim_enable_0(c: &Copy) {
    c.edit(
        "models.kicad_sch",
        "(lib_id \"lhw:AMP\")",
        "(lib_id \"lhw:AMP\") (property \"Sim.Enable\" \"0\" (at 0 0 0) (hide yes))",
    );
}

#[test]
fn c7_ic_left_out_of_the_simulation() {
    let no_u1 = |r: &Run| {
        assert_eq!(r.code, 0, "{}", r.err);
        assert!(!r.out.contains("U1"), "{}", r.out);
        assert!(r.out.contains("\nR1 /out /in 2k\n"), "{}", r.out);
    };
    let c = Copy::of(&data("models"));
    sim_enable_0(&c);
    no_u1(&import(&[&s(&c.path("models.kicad_pro"))]));
    // "Exclude from simulation" in the symbol properties instead.
    let c = Copy::of(&data("models"));
    let t = text(&c.path("models.kicad_sch"));
    let at = t.find("(lib_id \"lhw:AMP\")").expect("U1");
    let flag = at + t[at..].find("(exclude_from_sim no)").expect("flag");
    let t = format!("{}(exclude_from_sim yes){}", &t[..flag], &t[flag + 21..]);
    c.write("models.kicad_sch", &t);
    no_u1(&import(&[&s(&c.path("models.kicad_pro"))]));
}

#[test]
fn c8_pad_on_another_net_in_the_board() {
    let c = Copy::of(&example());
    c.edit("rc.kicad_pcb", "(net \"/in\")", "(net \"/x\")");
    let out = c.path("out.cir");
    let r = import(&[&s(&c.path("rc.kicad_pro")), "-o", &s(&out)]);
    assert_eq!(
        (r.code, r.err.as_str()),
        (
            0,
            "warning W1490: R1: schematic and board differ: pad 2 is on net '/x' in the board, \
             on '/in' in the schematic\n"
        )
    );
    assert!(text(&out).contains("\nR1 /out /in 1k\n"));
    // A footprint more and one less.
    c.edit(
        "rc.kicad_pcb",
        "\"Reference\" \"C1\"",
        "\"Reference\" \"C9\"",
    );
    let r = import(&[&s(&c.path("rc.kicad_pro"))]);
    let warnings: Vec<&str> = r.err.lines().collect();
    assert_eq!(
        warnings,
        [
            "warning W1490: C1: schematic and board differ: no footprint in the board",
            "warning W1490: C9: schematic and board differ: footprint not in the schematic",
            "warning W1490: R1: schematic and board differ: pad 2 is on net '/x' in the board, \
             on '/in' in the schematic",
        ]
    );
}

#[test]
fn c9_board_that_matches() {
    let r = import(&[&s(&example().join("rc.kicad_sch"))]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert!(example().join("rc.kicad_pcb").is_file());
}

/// SHA-256 of every KiCad file of the test projects and the example.
fn kicad_hashes() -> Vec<(PathBuf, String)> {
    let mut dirs = vec![example()];
    for e in fs::read_dir(data("")).expect("data").flatten() {
        if e.path().is_dir() {
            dirs.push(e.path());
        }
    }
    let mut out = Vec::new();
    for d in dirs {
        for e in fs::read_dir(&d).expect("project").flatten() {
            let p = e.path();
            if p.extension()
                .is_some_and(|x| x.to_string_lossy().starts_with("kicad_"))
            {
                out.push((p.clone(), sha256::hex(&fs::read(&p).expect("file"))));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn c10_kicad_files_stay_unchanged() {
    let before = kicad_hashes();
    assert!(before.len() >= 12, "{before:?}");
    let c = Copy::of(&example());
    let copied = kicad_hashes_of(&c.dir);
    for (p, _) in before.iter().filter(|(p, _)| {
        p.extension().is_some_and(|x| x == "kicad_sch") && !p.ends_with("amp.kicad_sch")
    }) {
        let r = import(&[&s(p), "-o", &s(&c.path("x.cir"))]);
        assert!(r.code == 0 || r.code == 1, "{}: {}", p.display(), r.err);
    }
    import(&[&s(&c.path("rc.kicad_pro")), "-o", &s(&c.path("rc.cir"))]);
    assert_eq!(kicad_hashes(), before);
    assert_eq!(kicad_hashes_of(&c.dir), copied);
}

fn kicad_hashes_of(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out: Vec<(PathBuf, String)> = fs::read_dir(dir)
        .expect("folder")
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.to_string_lossy().starts_with("kicad_"))
        })
        .map(|p| {
            let h = sha256::hex(&fs::read(&p).expect("file"));
            (p, h)
        })
        .collect();
    out.sort();
    out
}

#[test]
fn c11_output_is_never_a_kicad_file() {
    let c = Copy::of(&example());
    let before = kicad_hashes_of(&c.dir);
    for name in [
        "rc.kicad_sch",
        "rc.KICAD_PCB",
        "new.kicad_sym",
        "rc.kicad_pro",
    ] {
        let r = import(&[&s(&c.path("rc.kicad_pro")), "-o", &s(&c.path(name))]);
        assert_eq!(
            (r.code, r.out.as_str(), first_line(&r)),
            (
                2,
                "",
                "lohuwika: error: the output is a netlist, not a KiCad file"
            )
        );
    }
    assert_eq!(kicad_hashes_of(&c.dir), before);
    assert!(!c.path("new.kicad_sym").exists());
    // The project file is an input too.
    let toml = c.write("rc.lohuwika.toml", "netlist = \"circuit.cir\"\n");
    let r = import(&[&s(&c.path("rc.kicad_pro")), "-o", &toml]);
    assert_eq!(r.code, 2, "{}", r.err);
    assert_eq!(text(Path::new(&toml)), "netlist = \"circuit.cir\"\n");
}

#[test]
fn c12_broken_projects() {
    let c = Copy::of(&example());
    let sch = c.path("rc.kicad_sch");
    let full = text(&sch);
    let shown = s(&sch);
    c.write("rc.kicad_sch", &full[..full.len() / 2]);
    let r = import(&[&shown]);
    assert_eq!(r.code, 1);
    assert!(
        r.err.starts_with(&format!(
            "error E1490: {shown}: not a KiCad schematic (line "
        )),
        "{}",
        r.err
    );
    c.write("rc.kicad_sch", "(kicad_pcb (version 20260206))");
    assert_eq!(
        import(&[&shown]).err,
        format!("error E1490: {shown}: not a KiCad schematic (no kicad_sch list)\n")
    );
    c.write(
        "rc.kicad_sch",
        &full.replacen("(version 20260306)", "(version 20990101)", 1),
    );
    let r = import(&[&shown]);
    assert_eq!(
        (r.code, r.err),
        (
            1,
            format!(
                "error E1494: {shown}: file version 20990101 is newer than supported (20260306)\n"
            )
        )
    );
    let h = Copy::of(&data("hier"));
    let root = s(&h.path("hier.kicad_sch"));
    fs::remove_file(h.path("amp.kicad_sch")).expect("remove");
    let r = import(&[&root]);
    assert_eq!(
        (r.code, r.err.as_str()),
        (
            1,
            "error E1492: sheet file 'amp.kicad_sch' of sheet 'ch1' not found\n"
        )
    );
    h.edit("hier.kicad_sch", "\"amp.kicad_sch\"", "\"hier.kicad_sch\"");
    let r = import(&[&root]);
    assert_eq!(
        (r.code, r.err.as_str()),
        (1, "error E1495: sheet 'ch1' contains itself\n")
    );
}

#[test]
fn c13_file_that_does_not_exist() {
    for name in ["nope.kicad_sch", "nope.kicad_pro"] {
        let r = import(&[name]);
        assert_eq!(r.code, 1);
        assert!(
            r.err
                .starts_with(&format!("error E1498: {name}: cannot read: ")),
            "{}",
            r.err
        );
    }
}

#[test]
fn c14_labels_gnd_and_0_are_one_node() {
    let c = Copy::of(&data("models"));
    sim_enable_0(&c);
    let r = import(&[&s(&c.path("models.kicad_pro"))]);
    assert_eq!(
        (r.code, r.err.as_str()),
        (0, "warning: nets 'GND' and '0' both become node 0\n")
    );
    let l = lines(&r.out);
    assert!(l.contains(&"C1 /out 0 1u"), "{}", r.out);
    assert!(
        l.contains(&"V1 /in 0 PULSE(0 5 0 1u 1u 2.5m 5m)"),
        "{}",
        r.out
    );
    let nets = kicad::nets(&c.path("models.kicad_sch")).expect("nets");
    let names: Vec<&str> = nets.iter().map(|n| n.name.as_str()).collect();
    assert!(names.contains(&"GND") && names.contains(&"0"), "{names:?}");
    // Only one of both: no warning.
    let e = Copy::of(&example());
    assert_eq!(import(&[&s(&e.path("rc.kicad_sch"))]).err, "");
}

#[test]
fn c15_docs_page_links() {
    let (doc, base) = repo_doc("docs/api/import-kicad.md");
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
    let broken = doc.replace("](import-asc.md)", "](import-nope.md)");
    assert_eq!(broken_links(&broken, &base), ["import-nope.md"]);
}

#[test]
fn project_file_errors() {
    let c = Copy::of(&data("models"));
    let project = s(&c.path("models.kicad_pro"));
    let toml = s(&c.path("models.lohuwika.toml"));
    for (entries, want) in [
        ("U1 = 5\n", "U1: expected a part name or a table with part"),
        ("U1 = { gain = 1 }\n", "U1: part missing"),
        (
            "U1 = { part = \"x\", pins = [1] }\n",
            "U1: pins must be a list of pin numbers",
        ),
        (
            "U1 = { part = \"x\", g = [1] }\n",
            "U1: g must be a string, number or boolean",
        ),
        ("U1 = \"\"\n", "U1: part is empty"),
    ] {
        parts(&c, entries);
        let r = import(&[&project]);
        assert_eq!(
            (r.code, r.err),
            (1, format!("error E1496: {toml}:4: {want}\n")),
            "{entries}"
        );
    }
    c.write("models.lohuwika.toml", "[kicad\n");
    let r = import(&[&project]);
    assert_eq!(r.code, 1);
    assert!(
        r.err.starts_with(&format!("error E1496: {toml}:1: ")),
        "{}",
        r.err
    );
    parts(&c, "U1 = { part = \"x\", pins = [\"9\"] }\n");
    assert_eq!(
        import(&[&project]).err,
        "error E1497: U1: [kicad.parts]: pins names pin '9', the symbol has no such pin\n"
    );
}

/// LoHuWiKa#348: a project file that is there but cannot be read is an error; a missing one is not.
#[test]
fn project_file_that_cannot_be_read() {
    let c = Copy::of(&example());
    let project = s(&c.path("rc.kicad_pro"));
    let out = c.path("out.cir");
    let toml = c.path("rc.lohuwika.toml");
    let _ = fs::remove_file(&toml);
    let plain = import(&[&project]);
    assert_eq!((plain.code, plain.err.as_str()), (0, ""));
    // A folder of that name: no permissions needed, also for root.
    fs::create_dir(&toml).expect("folder");
    let r = import(&[&project, "-o", &s(&out)]);
    let start = format!("error E1498: {}: cannot read: ", s(&toml));
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(
        r.err.starts_with(&start) && r.err.lines().count() == 1,
        "{}",
        r.err
    );
    assert!(!out.exists());
    fs::remove_dir(&toml).expect("folder");
}

#[test]
fn sim_fields_that_cannot_be_used() {
    let c = Copy::of(&data("models"));
    parts(&c, U1_PART);
    let project = s(&c.path("models.kicad_pro"));
    c.edit(
        "models.kicad_sch",
        "\"Sim.Device\" \"V\"",
        "\"Sim.Device\" \"Z\"",
    );
    let r = import(&[&project]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (1, "", "error E1497: V1: Sim.Device 'Z' is not supported\n")
    );
    c.edit(
        "models.kicad_sch",
        "\"Sim.Device\" \"Z\"",
        "\"Sim.Device\" \"V\"",
    );
    c.edit("models.kicad_sch", "\"1=+ 2=-\"", "\"1=+ 3=-\"");
    assert_eq!(
        import(&[&project]).err,
        "error E1497: V1: Sim.Pins names pin '3', the symbol has no such pin\n"
    );
}

#[test]
fn wrong_command_lines() {
    for (args, want) in [
        (vec![], "import kicad needs a .kicad_pro or .kicad_sch file"),
        (
            vec!["a.sch"],
            "import kicad needs a .kicad_pro or .kicad_sch file",
        ),
        (
            vec!["a.kicad_sch", "b.kicad_sch"],
            "more than one project given",
        ),
        (vec!["a.kicad_sch", "-o"], "option -o needs a file name"),
        (
            vec!["a.kicad_sch", "--symbols", "x"],
            "unknown option '--symbols'",
        ),
    ] {
        let r = import(&args);
        assert_eq!(
            (r.code, r.out.as_str(), first_line(&r)),
            (2, "", format!("lohuwika: error: {want}").as_str())
        );
    }
}

#[test]
fn project_file_with_kicad_parts_passes_check_project() {
    let c = Copy::of(&example());
    let toml = c.write(
        "rc.lohuwika.toml",
        "netlist = \"circuit.cir\"\n\n[kicad.parts]\nR1 = \"generic_resistor\"\n",
    );
    let r = cli(&["check-project", &toml]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (0, "check-project: ok\n", "")
    );
    let r = import(&[&s(&c.path("rc.kicad_pro"))]);
    assert!(
        r.out.contains("\nXR1 /out /in generic_resistor\n"),
        "{}",
        r.out
    );
    // A misspelt table is still an error of the project file.
    c.write(
        "rc.lohuwika.toml",
        "netlist = \"circuit.cir\"\n\n[kicad_parts]\nR1 = \"x\"\n",
    );
    let r = cli(&["check-project", &toml]);
    assert_eq!(r.code, 1, "{} {}", r.out, r.err);
    assert!(
        r.out
            .contains("rc.lohuwika.toml:3: error E1500: kicad_parts: unknown key 'kicad_parts'"),
        "{} {}",
        r.out,
        r.err
    );
}

/// LoHuWiKa#355: warnings of a schematic that is not finished; the netlist is written all the same.
#[test]
fn warnings_of_an_unfinished_schematic() {
    let warnings = |name: &str, from: &str, to: &str| {
        let c = Copy::of(&data("models"));
        parts(&c, U1_PART);
        c.edit(name, from, to);
        let r = import(&[&s(&c.path("models.kicad_pro"))]);
        assert_eq!(r.code, 0, "{}", r.err);
        let ours = [".control", "not annotated", "two symbols"];
        let found = r.err.lines().filter(|l| ours.iter().any(|o| l.contains(o)));
        (found.map(str::to_owned).collect::<Vec<_>>(), r.out)
    };
    let sheet = "models.kicad_sch";
    let (found, netlist) = warnings(sheet, "(reference \"R1\")", "(reference \"R?\")");
    assert_eq!(found, ["warning: symbol R? is not annotated"]);
    assert!(lines(&netlist).contains(&"R? /out /in 2k"), "{netlist}");
    let (found, netlist) = warnings(sheet, "(reference \"C1\")", "(reference \"R1\")");
    assert_eq!(found, ["warning: two symbols have the reference R1"]);
    assert!(!netlist.contains("C1"), "{netlist}");
    let control = "\".tran 10u 5m\\n.control\\nrun\\n.endc\\n.temp 30\"";
    let (found, netlist) = warnings(sheet, "\".tran 10u 5m\"", control);
    assert_eq!(found, ["warning: .control blocks are left out"]);
    let all = lines(&netlist);
    assert_eq!(all[all.len() - 2..], [".tran 10u 5m", ".temp 30"]);
    // The schematic as it is has none of them.
    let (found, _) = warnings(sheet, "\".tran 10u 5m\"", "\".tran 10u 5m\"");
    assert_eq!(found, Vec::<String>::new());
}
