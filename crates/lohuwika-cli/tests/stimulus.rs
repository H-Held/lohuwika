// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Driving quantities, `.stim`, profiles and measurement files (LoHuWiKa#012): `lib012_cNN` is
//! check CNN of the ticket.

#[path = "../../lohuwika-cosim/tests/support/fake.rs"]
mod fake;
mod support;

use std::fs;
use std::path::{Path, PathBuf};

use support::{cli, meas_value, unique_temp_dir, Run, Table, NO_OP_WARNING, ROOT};

const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/stimulus");
const STEPS: &str = ".stim X1 x steps 0:1 1m:3 2m:2";
const COLUMN: &str = "s(x1.x)";

/// A folder for netlists and measurements, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let dir = unique_temp_dir("lohuwika-lib012");
        fs::create_dir_all(&dir).expect("folder");
        Self(dir)
    }

    fn write(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        fs::write(&path, text).expect("write");
        self.path(name)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }

    /// Run `t.cir` with `body`; the folder and the library do not show in the messages.
    fn run(&self, options: &[&str], body: &str) -> Run {
        let path = self.write("t.cir", &format!("test\n{body}\n.end\n"));
        let mut args = vec!["run", "--library", LIB];
        args.extend(options);
        args.push(&path);
        let mut r = cli(&args);
        let folder = self.0.to_string_lossy().replace('\\', "/");
        let shown = r.err.replace('\\', "/");
        r.err = shown.replace(&format!("{folder}/"), "");
        r.err = r.err.replace(&LIB.replace('\\', "/"), "lib");
        r
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The part with the drive `x` in V.
fn volts(lines: &str) -> String {
    format!("X1 a 0 generic_test_drive\nR1 a 0 1k\n{lines}")
}

/// The part with the drives `x` in V and `y` in W/m2.
fn both(lines: &str) -> String {
    format!("X1 a b 0 generic_test_drives\nR1 a 0 1k\nR2 b 0 1k\n{lines}")
}

fn run(options: &[&str], body: &str) -> Run {
    Folder::new().run(options, body)
}

/// Table of a run without any message.
fn table(body: &str) -> Table {
    let r = run(&[], body);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    Table::parse(&r.out)
}

/// The only message of a run that stops: `t.cir:<line>:1: <text>`.
fn refused(body: &str, line: usize, text: &str) {
    let r = run(&[], body);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
    assert_eq!(r.err, format!("t.cir:{line}:1: {text}\n"));
}

fn close(got: f64, want: f64, relative: f64) {
    assert!(
        (got - want).abs() <= relative * want.abs(),
        "{got}, not {want}"
    );
}

/// Every row of `column` after the function `want` of the time, relative error 1e-9 (the CSV has
/// 10 digits).
fn follows(t: &Table, column: &str, want: impl Fn(f64) -> f64) {
    for (&time, &v) in t.col("time").iter().zip(t.col(column)) {
        let w = want(time);
        assert!(
            (v - w).abs() <= 1e-9 * w.abs().max(1.0),
            "{v} at {time}, not {w}"
        );
    }
}

#[test]
fn lib012_c01_default_without_a_stimulus() {
    let t = table(&volts(".tran 1m 3m"));
    assert!(t.col(COLUMN).iter().chain(t.col("v(a)")).all(|v| *v == 3.0));
    let r = run(&[], &volts(".op"));
    assert!(r.out.contains("s(x1.x),3,V\n"), "{}", r.out);
}

/// Copy of the test library with one text replaced in one part file.
fn changed(file: &str, old: &str, new: &str) -> Folder {
    let lib = Folder::new();
    for f in [
        "parts/generic_test_drive.toml",
        "parts/generic_test_drives.toml",
        "parts/data/run.csv",
        "parts/data/shaft.csv",
        "profiles/test_voltage.csv",
        "library.toml",
    ] {
        let mut text = fs::read_to_string(Path::new(LIB).join(f)).expect("file");
        if f == "library.toml" {
            // Without the shipped library: its path is relative.
            text.truncate(text.find("\n# The shipped").expect("dependency"));
        }
        if f == file {
            assert!(text.contains(old), "{file} has no {old}");
            text = text.replacen(old, new, 1);
        }
        lib.write(f, &text);
    }
    lib
}

/// First error of the tests of a changed library.
fn library_error(lib: &Folder) -> String {
    let r = cli(&["library-test", &lib.path("")]);
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    let text = format!("{}{}", r.err, r.out).replace('\\', "/");
    let first = text.lines().find_map(|l| l.find("error[").map(|k| &l[k..]));
    first.expect("error").to_owned()
}

const DRIVE: &str = "parts/generic_test_drive.toml";
const DRIVES: &str = "parts/generic_test_drives.toml";

#[test]
fn lib012_c02_name_of_a_drive() {
    let lib = changed(DRIVE, "name = \"x\"", "name = \"Bad-Name\"");
    let want = "error[E0012]: name `Bad-Name` of [[drives]] entry 1 is not valid";
    assert_eq!(library_error(&lib), want);
}

#[test]
fn lib012_c03_constant() {
    let t = table(&volts(".stim X1 x constant 4.5\n.tran 1m 3m"));
    assert!(t.col(COLUMN).iter().chain(t.col("v(a)")).all(|v| *v == 4.5));
}

/// Steps of [`STEPS`] in a table: edges shorter than 1 ns.
fn stepped(t: &Table) {
    let mut seen = [0; 3];
    for (&time, &v) in t.col("time").iter().zip(t.col(COLUMN)) {
        let k = [1e-3, 2e-3].iter().filter(|e| time >= **e - 1e-12).count();
        let edge = [1e-3, 2e-3]
            .iter()
            .any(|e| (e - 1e-9..*e - 1e-12).contains(&time));
        if !edge {
            assert_eq!(v, [1.0, 3.0, 2.0][k], "{time}");
            seen[k] += 1;
        }
    }
    assert!(seen.iter().all(|n| *n > 0), "{seen:?}");
}

#[test]
fn lib012_c04_steps() {
    let t = table(&volts(&format!("{STEPS}\n.tran 10u 3m 0 10u")));
    stepped(&t);
    for (time, v) in [(0.0, 1.0), (0.5e-3, 1.0), (1.5e-3, 3.0), (3e-3, 2.0)] {
        assert_eq!(t.at(COLUMN, time), v);
    }
}

#[test]
fn lib012_c05_ramp() {
    let t = table(&volts(".stim X1 x ramp 0 10 1m 3m\n.tran 1m 4m 0 1m"));
    close(t.at(COLUMN, 2e-3), 5.0, 1e-9);
    follows(&t, COLUMN, |t| ((t - 1e-3) * 5e3).clamp(0.0, 10.0));
}

const MEASURED: &str = "# Source: example\n\
                        time[ms],speed[V],other[A]\n0,1,7\n1,4,7\n2.5,2,7\n";

#[test]
fn lib012_c06_measurement() {
    let f = Folder::new();
    f.write("Data 1/meas.csv", MEASURED);
    let body = volts(".stim X1 x pwl file=\"Data 1/meas.csv\" col=speed\n.tran 1m 4m 0 0.3m");
    let r = f.run(&[], &body);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    // The last value holds after the file.
    follows(&Table::parse(&r.out), COLUMN, |t| {
        if t <= 1e-3 {
            1.0 + 3e3 * t
        } else {
            (4.0 - 2.0 * (t - 1e-3) / 1.5e-3).max(2.0)
        }
    });
}

#[test]
fn lib012_c07_sine() {
    for solver in ["", ".options method=gear\n"] {
        let body = volts(&format!(
            ".stim X1 x sine 5 2 1k 0\n{solver}.tran 1m 3m 0 1m"
        ));
        let t = table(&body);
        let v = t.col(COLUMN);
        let least = v.iter().copied().fold(f64::INFINITY, f64::min);
        let most = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        assert!((least - 3.0).abs() < 1e-3 && (most - 7.0).abs() < 1e-3);
        // Rising through 5 V: at 1 ms and at 2 ms.
        let time = t.col("time");
        let rising: Vec<f64> = (1..v.len())
            .filter(|&k| v[k - 1] < 5.0 && v[k] >= 5.0)
            .map(|k| time[k - 1] + (time[k] - time[k - 1]) * (5.0 - v[k - 1]) / (v[k] - v[k - 1]))
            .collect();
        assert!(rising.len() >= 2, "{rising:?}");
        assert!((rising[1] - rising[0] - 1e-3).abs() < 1e-6, "{rising:?}");
    }
}

#[test]
fn lib012_c08_day() {
    let t = table(&both(
        ".stim X1 y profile day_irradiance\n.tran 300 86400 0 3600",
    ));
    for (hour, want) in [(0.0, 0.0), (6.0, 0.0), (12.0, 1000.0), (18.0, 0.0)] {
        let got = t.at("s(x1.y)", hour * 3600.0);
        assert!((got - want).abs() <= 1e-3, "{got} at {hour}:00");
    }
}

/// Mean and standard deviation over the time.
fn statistics(t: &Table, column: &str) -> (f64, f64) {
    let (time, v) = (t.col("time"), t.col(column));
    let (mut length, mut sum, mut square) = (0.0, 0.0, 0.0);
    for k in 1..v.len() {
        let (dt, a, b) = (time[k] - time[k - 1], v[k - 1], v[k]);
        length += dt;
        sum += dt * 0.5 * (a + b);
        square += dt * (a * a + a * b + b * b) / 3.0;
    }
    let mean = sum / length;
    (mean, (square / length - mean * mean).sqrt())
}

#[test]
fn lib012_c09_random() {
    let body = volts(".stim X1 x random 5 0.5 100 seed=3\n.tran 1m 10");
    let (a, b) = (run(&[], &body), run(&[], &body));
    assert_eq!((a.code, a.err.as_str()), (0, ""));
    assert_eq!(a.out, b.out);
    let (mean, deviation) = statistics(&Table::parse(&a.out), COLUMN);
    assert!((mean - 5.0).abs() < 0.05, "{mean}");
    assert!((deviation / 0.5 - 1.0).abs() < 0.05, "{deviation}");
    let other = run(&[], &body.replace("seed=3", "seed=4"));
    assert_ne!(a.out, other.out);
}

#[test]
fn lib012_c10_random_without_seed() {
    refused(
        &volts(".stim X1 x random 5 0.5 100\n.tran 1m 1"),
        4,
        "error[E0266]: random stimulus needs seed",
    );
}

#[test]
fn lib012_c11_unknown_mode() {
    refused(
        &volts(".stim X1 x wobble 5\n.tran 1m 1"),
        4,
        "error[E0268]: unknown stimulus mode 'wobble'",
    );
}

#[test]
fn lib012_c12_unknown_drive() {
    refused(
        &volts(".stim X1 y constant 5\n.tran 1m 1"),
        4,
        "error[E0267]: unknown drive 'y' for part 'generic_test_drive'",
    );
}

#[test]
fn lib012_c13_steps_in_wrong_order() {
    refused(
        &volts(".stim X1 x steps 1m:1 0:2\n.tran 1m 1"),
        4,
        "error[E0269]: steps: time not increasing",
    );
}

#[test]
fn lib012_c14_steps_are_hit_with_a_large_step() {
    for solver in ["", ".options method=gear\n"] {
        stepped(&table(&volts(&format!(
            "{STEPS}\n{solver}.tran 1m 3m 0 1m"
        ))));
    }
}

#[test]
fn lib012_c15_ramp_backwards() {
    refused(
        &volts(".stim X1 x ramp 0 10 3m 1m\n.tran 1m 1"),
        4,
        "error[E0269]: ramp: t_end <= t_start",
    );
}

/// Number of the W0260 line in `err`, which has nothing else.
fn clamped(err: &str) -> usize {
    let head = "warning: W0260 drive 'x' of 'X1' clamped to [0, 10] ";
    let n = err
        .strip_prefix(head)
        .and_then(|s| s.strip_suffix(" times\n"));
    n.and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{err}"))
}

#[test]
fn lib012_c16_clamped_at_the_limit() {
    let r = run(&[], &volts(".stim X1 x constant 12\n.tran 1m 3m"));
    assert_eq!(r.code, 0);
    let t = Table::parse(&r.out);
    assert!(t.col(COLUMN).iter().all(|v| *v == 10.0));
    assert_eq!(clamped(&r.err), t.col("time").len());
}

#[test]
fn lib012_c17_no_warning_inside_the_limits() {
    for lines in [
        ".stim X1 x constant 10",
        ".stim X1 x constant 0",
        ".stim X1 x sine 5 5 1k",
        ".stim X1 x ramp 0 10 0 2m",
    ] {
        table(&volts(&format!("{lines}\n.tran 1m 3m")));
    }
}

#[test]
fn lib012_c18_shipped_profiles_have_licence_and_source() {
    let folder = Path::new(ROOT).join("library/profiles");
    let mut names = Vec::new();
    for e in fs::read_dir(folder).expect("folder") {
        let path = e.expect("entry").path();
        let text = fs::read_to_string(&path).expect("text");
        assert!(
            text.starts_with("# SPDX-License-Identifier: CC-BY-4.0\n"),
            "{path:?}"
        );
        assert!(
            text.contains("\n# Source: synthetic, generated by the LoHuWiKa authors\n"),
            "{path:?}"
        );
        names.push(path.file_name().expect("name").to_os_string());
    }
    names.sort();
    let want = [
        "day_irradiance.csv",
        "gusty_wind.csv",
        "urban_scooter_drive.csv",
    ];
    assert_eq!(names, want);
}

#[test]
fn lib012_c19_unit_of_a_profile() {
    refused(
        &both(".stim X1 y profile urban_scooter_drive\n.tran 1 600"),
        5,
        "error[E0265]: drive 'y' of 'X1' needs unit W/m2, profile gives km/h",
    );
}

/// The test library with the drive `x` in `unit`, and the shipped profiles.
fn in_unit(unit: &str) -> Folder {
    let lib = changed(DRIVE, "unit = \"V\"", &format!("unit = \"{unit}\""));
    let text = fs::read_to_string(lib.path(DRIVE)).expect("part");
    lib.write(DRIVE, &text.replace("max = \"10 V\"", "max = 100"));
    lib
}

#[test]
fn lib012_c20_wind() {
    let lib = in_unit("m/s");
    let shipped = format!("{ROOT}/library");
    let once = |profile: &str| {
        let f = Folder::new();
        let body = volts(&format!(".stim X1 x profile {profile}\n.tran 1 600"));
        let net = f.write("t.cir", &format!("t\n{body}\n.end\n"));
        let r = cli(&[
            "run",
            "--library",
            &shipped,
            "--library",
            &lib.path(""),
            &net,
        ]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        r.out
    };
    let out = once("gusty_wind");
    assert_eq!(out, once("gusty_wind"));
    let t = Table::parse(&out);
    let (mean, deviation) = statistics(&t, COLUMN);
    assert!((mean - 8.0).abs() < 0.5, "{mean}");
    assert!(deviation > 0.5, "{deviation}");
    assert!(t.col(COLUMN).iter().all(|v| *v >= 0.0));
    // 22 km/h at 17 s in m/s.
    close(
        Table::parse(&once("urban_scooter_drive")).at(COLUMN, 17.0),
        22.0 / 3.6,
        1e-9,
    );
}

/// C22 to C26 on the command line; `measurement.rs` in lohuwika-libformat has the reader itself.
#[test]
fn lib012_c22_to_c26_broken_measurements() {
    let f = Folder::new();
    let cases = [
        (
            "time[s],x[V]\n0,1\n1,1\n1,2\n",
            "error[E0260]: measurement 'm.csv': time not strictly increasing at row 3",
        ),
        (
            "time[s],x[furlong]\n0,1\n",
            "error[E0261]: measurement 'm.csv': unknown unit 'furlong' in column 'x'",
        ),
        (
            "time[s],x[V]\n0,1\n1,2,3\n",
            "error[E0262]: measurement 'm.csv': row 2 has 3 fields, header has 2",
        ),
        (
            "time[s],x[V]\n0,1\n1,nan\n",
            "error[E0263]: measurement 'm.csv': value not a finite number at row 2, column 'x'",
        ),
        (
            "time[s],a[V],b[V]\n0,1,2\n",
            "error[E0273]: measurement 'm.csv': several columns, choose one with col=: a, b",
        ),
    ];
    let body = volts(".stim X1 x pwl file=m.csv\n.tran 1m 1m");
    for (text, want) in cases {
        f.write("m.csv", text);
        let r = f.run(&[], &body);
        assert_eq!((r.code, r.out.as_str()), (1, ""));
        assert_eq!(r.err, format!("t.cir:4:1: {want}\n"));
    }
    f.write("m.csv", "time[s],x[V]\n0,1\n1,2\n");
    assert_eq!(f.run(&[], &body).code, 0);
}

#[test]
fn lib012_c26_missing_files() {
    refused(
        &volts(".stim X1 x pwl file=no/Such.csv\n.tran 1m 1m"),
        4,
        "error[E0264]: measurement 'no/Such.csv' not found or unreadable",
    );
    refused(
        &volts(".stim X1 x profile no_such\n.tran 1m 1m"),
        4,
        "error[E0264]: measurement 'lib/profiles/no_such.csv' not found or unreadable",
    );
}

const SHAFT: &str = "column = \"speed\"\nunit = \"rad/s\"";

#[test]
fn lib012_c27_reference_in_another_unit_of_the_quantity() {
    let r = cli(&["library-test", LIB, "--part", "generic_test_drives"]);
    assert_eq!(r.code, 0, "{}", r.out);
    let line = "PASS generic_test_drives reference_in_other_units\n";
    assert!(r.out.contains(line), "{}", r.out);
    // A wrong value in the file is seen.
    let lib = changed("parts/data/shaft.csv", "0.5,300", "0.5,310");
    let r = cli(&[
        "library-test",
        &lib.path(""),
        "--part",
        "generic_test_drives",
    ]);
    assert_eq!(r.code, 1);
    let want = "got 31.4159, expected 32.4631";
    assert!(r.out.contains(want), "{}", r.out);
}

#[test]
fn lib012_c28_reference_of_another_quantity() {
    let error = |new: &str| library_error(&changed(DRIVES, SHAFT, new));
    assert_eq!(
        error("column = \"load\"\nunit = \"rad/s\""),
        "error[E0031]: column `load` is in `A`, the probe in `rad/s`"
    );
    // Without `unit` a voltage probe is in V.
    assert_eq!(
        error("column = \"speed\""),
        "error[E0031]: column `speed` is in `rpm`, the probe in `V`"
    );
    let got = error("column = \"torque\"\nunit = \"N*m\"");
    let want = "shaft.csv': no column 'torque'; columns: speed, load";
    assert!(
        got.starts_with("error[E0273]") && got.ends_with(want),
        "{got}"
    );
}

#[test]
fn lib012_c29_one_reference_test_per_mode() {
    let r = cli(&["library-test", LIB, "--part", "generic_test_drives"]);
    assert_eq!(r.code, 0, "{}", r.out);
    for name in [
        "constant",
        "steps",
        "ramp",
        "pwl",
        "sine",
        "profile_volts",
        "profile_sun",
        "random",
    ] {
        let line = format!("PASS generic_test_drives {name}\n");
        assert!(r.out.contains(&line), "{name}: {}", r.out);
    }
}

#[test]
fn lib012_c30_files_are_only_read() {
    let f = Folder::new();
    // Line ends and comments that a writer would change.
    let text = "# Source: x\r\ntime[s],x[mV]\r\n0,1\r\n\r\n1,2";
    let path = f.write("m.csv", text);
    let profile = Path::new(ROOT).join("library/profiles/day_irradiance.csv");
    let before = fs::read(&profile).expect("profile");
    let body = both(".stim X1 x pwl file=m.csv\n.stim X1 y profile day_irradiance\n.tran 1 10");
    assert_eq!(f.run(&[], &body).code, 0);
    assert_eq!(fs::read(&path).expect("file"), text.as_bytes());
    assert_eq!(fs::read(&profile).expect("profile"), before);
}

// Beyond the numbered checks.

#[test]
fn malformed_lines_are_refused() {
    for (line, want) in [
        (
            ".stim X1",
            "error[E0270]: .stim: expected .stim <instance> <drive> <mode> <arguments>",
        ),
        (
            ".stim X1 x",
            "error[E0270]: no stimulus mode; modes: constant, steps, ramp, pwl, sine, profile, \
             random",
        ),
        (
            ".stim X1 x constant 1 2",
            "error[E0270]: constant: 2 values given; expected constant <v>",
        ),
        (
            ".stim X1 x random 1 1 1 seed=1.5",
            "error[E0270]: random: seed '1.5' is not a whole number from 0 on; expected random \
             <mean> <sigma> <bandwidth_Hz> seed=<n>",
        ),
        (
            ".stim X9 x constant 1",
            "error[E0271]: .stim: no library part instance 'X9'",
        ),
        (
            ".stim X1 x constant 1\n.stim x1 X constant 1",
            "error[E0272]: drive 'x' of 'x1' has two .stim lines, the first at t.cir:4",
        ),
    ] {
        let r = run(&[], &volts(&format!("{line}\n.tran 1m 1m")));
        assert_eq!(r.code, 1);
        let last = 3 + line.lines().count();
        assert_eq!(r.err, format!("t.cir:{last}:1: {want}\n"));
    }
    // Without a library, and inside of a subcircuit.
    let f = Folder::new();
    let net = f.write(
        "t.cir",
        "t\nR1 a 0 1\nV1 a 0 1\n.stim X1 x constant 1\n.op\n",
    );
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 1);
    let want = "E0271: .stim: no library part instance 'X1'";
    assert!(r.err.contains(want), "{}", r.err);
    let body = ".subckt s a\nX1 a 0 generic_test_drive\n.stim X1 x constant 1\n.ends\n\
                X2 b s\nR1 b 0 1\n.op";
    let r = run(&[], body);
    assert_eq!(r.code, 1);
    let want = "t.cir:4: error: x2: directives inside subcircuits are not evaluated\n";
    assert_eq!(r.err, want);
}

#[test]
fn case_parameters_and_subcircuits() {
    let body = ".param v=2 t=1m\n.subckt s a\nXin a 0 generic_test_drive\n.ends\n\
                XK b s\nR1 b 0 1k\n.stim xk.XIN X Steps {t*0}:{v} {t}:{v*2}\n.tran 1m 2m";
    let t = table(body);
    assert_eq!(t.at("s(xk.xin.x)", 0.5e-3), 2.0);
    assert_eq!(t.at("v(b)", 2e-3), 4.0);
}

#[test]
fn before_the_first_step_the_default_holds() {
    let t = table(&volts(".stim X1 x steps 1m:7\n.tran 1m 2m"));
    assert_eq!((t.at(COLUMN, 0.5e-3), t.at(COLUMN, 2e-3)), (3.0, 7.0));
}

/// Same values with every solver and kind of run.
#[test]
fn every_solver_path_has_the_drive() {
    let f = Folder::new();
    let lines = |more: &str| volts(&format!("{STEPS}\n.tran 1m 3m 0 1m\n{more}"));
    let measured = ".meas tran mid find v(a) at=1.5m\n.meas tran last find v(a) at=2.5m";
    for (options, more) in [
        (&[][..], ""),
        (&["--fast"], ""),
        (&["--record", "none"], ""),
        (&["--ratings", "off"], ""),
        (&[], ".options method=trap\n"),
        (&[], ".options method=gear\n"),
    ] {
        let r = f.run(options, &lines(&format!("{more}{measured}")));
        assert_eq!(r.code, 0, "{options:?}: {}", r.err);
        close(meas_value(&r.err, "mid"), 3.0, 1e-9);
        close(meas_value(&r.err, "last"), 2.0, 1e-9);
    }
    let power = f.write("p.csv", "time_s,part,domain,state,clock_hz\n");
    let r = f.run(&["--power", &power], &lines(measured));
    if r.code == 0 {
        close(meas_value(&r.err, "mid"), 3.0, 1e-9);
    }
    // Co-simulation with a script that does nothing.
    let fake = fake::Fake::start(fake::Script::default());
    let toml = format!(
        "[[endpoint]]\nname = \"u1\"\naddress = \"{}\"\nencoding = \"json\"\ntimeout_ms = 5000\n\
         [[endpoint.pin]]\npin = \"IN\"\nnet = \"a\"\nmode = \"in\"\nthreshold_low = 0.5\n\
         threshold_high = 2.0\n",
        fake.address()
    );
    let config = f.write("c.toml", &toml);
    let r = f.run(&["--cosim", &config], &lines(measured));
    fake.finish();
    assert_eq!(r.code, 0, "{}", r.err);
    close(meas_value(&r.err, "mid"), 3.0, 1e-9);
}

#[test]
fn start_without_operating_point() {
    let r = run(&[], &volts(&format!("{STEPS}\n.tran 1m 3m 0 1m uic")));
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(!r.err.contains(NO_OP_WARNING));
    assert_eq!(Table::parse(&r.out).at(COLUMN, 1.5e-3), 3.0);
}

#[test]
fn sweep_steps_and_tolerance_runs() {
    let f = Folder::new();
    let r = f.run(
        &[],
        &volts(".param p=1\n.stim X1 x constant {4*p}\n.dc param p 1 4 1"),
    );
    assert_eq!((r.code, clamped(&r.err)), (0, 2));
    assert_eq!(Table::parse(&r.out).col(COLUMN), [4.0, 8.0, 10.0, 10.0]);

    let r = f.run(
        &[],
        &volts(".param p=1\n.stim X1 x constant {4*p}\n.tran 1m 1m\n.step param p list 1 3"),
    );
    assert_eq!(r.code, 0, "{}", r.err);
    let text = "warning: W0260 drive 'x' of 'X1' clamped to [0, 10]";
    let (first, second) = r.err.split_once("step 2/2").expect("two steps");
    assert!(
        !first.contains("W0260") && second.contains(text),
        "{}",
        r.err
    );
    let t = Table::parse(&r.out);
    assert_eq!(
        t.col(COLUMN).first().zip(t.col(COLUMN).last()),
        Some((&4.0, &10.0))
    );

    let r = f.run(
        &["--mc", "2", "--seed", "1"],
        &volts(".tol R1 5\n.stim X1 x constant 12\n.tran 1m 1m"),
    );
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(r.err.matches(text).count(), 2, "{}", r.err);
}

#[test]
fn clamps_are_counted_in_every_kind_of_run() {
    let f = Folder::new();
    let body = volts(".stim X1 x sine 5 9 1k\n.tran 1m 2m 0 1m\n.meas tran m max v(a)");
    let r = f.run(&[], &body);
    let line = |err: &str| {
        let hit = err.lines().find(|l| l.contains("W0260"));
        hit.unwrap_or_else(|| panic!("{err}")).to_owned() + "\n"
    };
    // Rows with the sine beyond the limits.
    let t = Table::parse(&r.out);
    let beyond = t.col("time").iter().filter(|&&time| {
        let v = 5.0 + 9.0 * lohuwika_math::sin(std::f64::consts::TAU * 1e3 * time);
        !(-1e-6..=10.0 + 1e-6).contains(&v)
    });
    let n = clamped(&line(&r.err));
    assert_eq!(n, beyond.count());
    for options in [&["--record", "none"][..], &["--ratings", "off"]] {
        assert_eq!(clamped(&line(&f.run(options, &body).err)), n, "{options:?}");
    }
    let r = f.run(&[], &volts(".stim X1 x constant 12\n.op"));
    assert_eq!((r.code, clamped(&r.err)), (0, 1));
}

#[test]
fn a_changed_file_is_another_result() {
    let f = Folder::new();
    f.write(
        "t.lohuwika.toml",
        "[simulation]\ncache_min_seconds = 0\ncache_dir = \"cache\"\n",
    );
    f.write("m.csv", "time[s],x[V]\n0,1\n1,20\n");
    let body = volts(".stim X1 x pwl file=m.csv\n.tran 0.1 1");
    let first = f.run(&["--cache"], &body);
    assert!(first.err.starts_with("cache: stored\n"), "{}", first.err);
    let second = f.run(&["--cache"], &body);
    assert!(second.err.starts_with("cache: hit"), "{}", second.err);
    assert_eq!(first.out, second.out);
    // A stored result has the warning too.
    let last = |r: &Run| r.err.lines().last().map(str::to_owned);
    assert_eq!(last(&first), last(&second));
    assert!(second.err.contains("W0260"), "{}", second.err);
    let stored = f.path("r.bin");
    let r = f.run(&["--format", "bin", "-o", &stored], &body);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(f.run(&["--reuse", &stored], &body).out, first.out);
    // People share result files: they name the file, but not its folder (LoHuWiKa#270).
    let bytes = fs::read(&stored).expect("result file");
    let has = |text: &str| bytes.windows(text.len()).any(|w| w == text.as_bytes());
    let folder = f.0.file_name().expect("name").to_string_lossy();
    assert!(has("stimulus m.csv "));
    assert!(!has(&folder), "the folder is in the file");

    f.write("m.csv", "time[s],x[V]\n0,1\n1,5\n");
    let r = f.run(&["--cache"], &body);
    assert!(r.err.contains("cache: stored"), "{}", r.err);
    assert_eq!(Table::parse(&r.out).at(COLUMN, 1.0), 5.0);
    let r = f.run(&["--reuse", &stored], &body);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("stimulus "), "{}", r.err);
}

/// `lohuwika test` runs to its own stop time: the noise must not end at `.tran`.
#[test]
fn random_covers_the_time_of_a_test() {
    let f = Folder::new();
    let body = volts(".stim X1 x random 5 0.5 100 seed=3\n.tran 1m 50m");
    f.write("t.cir", &format!("t\n{body}\n.end\n"));
    let project = f.write(
        "t.lohuwika.toml",
        "netlist = \"t.cir\"\n[[tests]]\nname = \"long\"\nrun = { analysis = \"tran\", stop = \
         \"200 ms\" }\nexpect = [{ probe = \"v(a)\", at = \"200 ms\", min = \"0 V\" }]\n",
    );
    let out = f.path("out.csv");
    let r = cli(&[
        "test",
        &project,
        "--library",
        LIB,
        "--test",
        "long",
        "-o",
        &out,
    ]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let t = Table::parse(&fs::read_to_string(&out).expect("CSV"));
    assert_ne!(t.at("v(a)", 0.15), t.at("v(a)", 0.2));
}

#[test]
fn names_of_drives_are_unique_in_the_part() {
    let taken = "[model]\nkind = \"behavioral\"\n";
    for (old, new, want) in [
        (
            taken,
            "[[drives]]\nname = \"x\"\nunit = \"A\"\ndefault = 0\n\n[model]\nkind = \"behavioral\"\n",
            "error[E0013]: name `x` is already used by a drive",
        ),
        (
            taken,
            "[model]\nkind = \"behavioral\"\n[[model.signals]]\nname = \"x\"\nexpr = \"1\"\n",
            "error[E0013]: name `x` is already used by a drive",
        ),
        (
            "[[drives]]",
            "[[parameters]]\nname = \"x\"\ntype = \"real\"\nunit = \"V\"\ndefault = 1\n\n[[drives]]",
            "error[E0013]: name `x` is already used by a parameter",
        ),
        (
            "default = 3",
            "default = 30",
            "error[E0033]: `default` (30) of drive `x` is outside [0, 10]",
        ),
        (
            "min = 0",
            "min = 20",
            "error[E0034]: `min` (20) of drive `x` is greater than `max` (10)",
        ),
        (
            "unit = \"V\"\ndefault",
            "unit = \"Volt\"\ndefault",
            "error[E0030]: unknown unit `Volt` for drive `x`",
        ),
        (
            "default = 3",
            "default = 3\nlowest = 1",
            "error[E0004]: unknown key `lowest` in drive",
        ),
        (
            "format_version = \"0.2\"",
            "format_version = \"0.1\"",
            "error[E0003]: `[[drives]]` needs format_version `0.2`",
        ),
    ] {
        let got = library_error(&changed(DRIVE, old, new));
        assert!(got.starts_with(want) || want.contains("E0004"), "{got}");
        assert_eq!(got[..12], want[..12], "{got}");
    }
}

#[test]
fn a_profile_in_two_libraries_is_refused() {
    let lib = changed(DRIVE, "V(out", "V(out");
    let mine = lib.write("profiles/day_irradiance.csv", "time[s],x[V]\n0,1\n");
    let f = Folder::new();
    let body = volts(".stim X1 x profile day_irradiance\n.op");
    let net = f.write("t.cir", &format!("t\n{body}\n"));
    let shipped = format!("{ROOT}/library");
    let run = || {
        cli(&[
            "run",
            "--library",
            &shipped,
            "--library",
            &lib.path(""),
            &net,
        ])
    };
    let r = run();
    assert_eq!(r.code, 1);
    let want = "error[E0270]: profile: 'day_irradiance' is in several libraries: ";
    assert!(r.err.contains(want), "{}", r.err);
    fs::remove_file(mine).expect("remove");
    assert!(run().err.contains("error[E0265]"));
}

#[test]
fn stimuli_of_a_reference_test_are_checked() {
    for (old, new, want) in [
        (
            "x = \"constant 4.5\"",
            "z = \"constant 4.5\"",
            "error[E0267]: unknown drive 'z' for part 'generic_test_drives'",
        ),
        (
            "x = \"constant 4.5\"",
            "x = \"wobble\"",
            "error[E0268]: unknown stimulus mode 'wobble'",
        ),
        (
            "x = \"constant 4.5\"",
            "x = 4.5",
            "error[E0006]: stimulus of drive `x` must be a string, found",
        ),
        (
            "file=data/run.csv col=level",
            "file=data/run.csv col=sun",
            "error[E0265]: drive 'x' needs unit V, pwl gives W/m2",
        ),
        (
            "file=data/run.csv col=level",
            "file=data/none.csv col=level",
            "error[E0090]: data file `data/none.csv` not found",
        ),
    ] {
        let got = library_error(&changed(DRIVES, old, new));
        assert!(got.starts_with(want), "{got}");
    }
}

/// A binary file has the columns the user sees. A part with a hidden column cannot be taken
/// again; the result must not have columns in the wrong place.
#[test]
fn reuse_without_a_hidden_column_is_refused() {
    let f = Folder::new();
    let net = f.write(
        "t.cir",
        "t\nV1 vdd 0 5\nV2 p 0 PWL(0 0 1m 1)\nX1 p 0 vdd 0 o generic_opamp\nR1 o 0 1k\n\
         .tran 1m 1m\n.end\n",
    );
    let shipped = format!("{ROOT}/library");
    let bin = f.path("r.bin");
    let run = |more: &[&str]| {
        let mut args = vec!["run", "--library", &shipped, &net];
        args.extend(more);
        cli(&args)
    };
    assert_eq!(run(&["--format", "bin", "-o", &bin]).code, 0);
    let r = run(&["--reuse", &bin]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    let want = "lohuwika: error E1461: result file has no circuit information\n";
    assert_eq!(r.err, want);
}

#[test]
fn files_are_relative_to_the_file_of_the_line() {
    let f = Folder::new();
    f.write("sub/m.csv", "time[s],x[mV]\n-1,0\n1,4000\n");
    f.write("sub/x.inc", ".stim X1 x pwl file=m.csv\n");
    let r = f.run(&[], &volts(".include sub/x.inc\n.tran 0.1 2"));
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    // The part before 0 s does not count; the last value holds.
    follows(&Table::parse(&r.out), COLUMN, |t| (2.0 + 2.0 * t).min(4.0));
    let r = f.run(&[], &volts(".stim X1 x pwl file=m.csv\n.tran 0.1 2"));
    assert!(
        r.err.contains("error[E0264]: measurement 'm.csv'"),
        "{}",
        r.err
    );
}

#[test]
fn files_and_noise_are_clamped_too() {
    let f = Folder::new();
    f.write("m.csv", "time[s],x[V]\n0,-5\n1,15\n");
    let r = f.run(&[], &volts(".stim X1 x pwl file=m.csv\n.tran 0.1 1"));
    assert!(clamped(&r.err) > 2);
    follows(&Table::parse(&r.out), COLUMN, |t| {
        (20.0 * t - 5.0).clamp(0.0, 10.0)
    });
    let r = f.run(&[], &volts(".stim X1 x random 9 2 100 seed=1\n.tran 1m 1"));
    assert!(clamped(&r.err) > 10);
    let t = Table::parse(&r.out);
    assert!(t.col(COLUMN).iter().all(|v| (0.0..=10.0).contains(v)));
    assert!(t.col(COLUMN).contains(&10.0));
}

/// Values of elements are fixed for the run.
#[test]
fn element_values_cannot_follow_a_drive() {
    let element = "[model]\nkind = \"behavioral\"\n\n[[model.elements]]\nname = \"R1\"\n\
                   type = \"R\"\nnodes = [\"out\", \"gnd\"]\nparams = { r = \"{1 + x}\" }\n";
    let lib = changed(DRIVE, "[model]\nkind = \"behavioral\"\n", element);
    let r = cli(&[
        "library-test",
        &lib.path(""),
        "--part",
        "generic_test_drive",
    ]);
    assert_eq!(r.code, 1);
    assert!(
        r.out.contains("E0209") || r.err.contains("E0209"),
        "{}{}",
        r.out,
        r.err
    );
}
