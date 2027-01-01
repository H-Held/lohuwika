// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Fuses (LoHuWiKa#038): `cNN` is check CNN of the ticket. The fixtures in `fixtures/fuse` are not
//! below `library/tests`: the old C++ program of the differential test does not know them
//! (TC-038-2).

mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{check_expected, describe, run, scratch_dir};
use lohuwika_libformat::part::fuse::FuseElement;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fuse");
const LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");

const FAMILIES: [&str; 16] = [
    "generic_fuse_blade_maxi",
    "generic_fuse_blade_micro2",
    "generic_fuse_blade_mini",
    "generic_fuse_blade_regular",
    "generic_fuse_cart_5x20_fast",
    "generic_fuse_cart_5x20_slow",
    "generic_fuse_cart_6p3x32_fast",
    "generic_fuse_cart_6p3x32_slow",
    "generic_fuse_smd_0402_fast",
    "generic_fuse_smd_0402_slow",
    "generic_fuse_smd_0603_fast",
    "generic_fuse_smd_0603_slow",
    "generic_fuse_smd_1206_fast",
    "generic_fuse_smd_1206_slow",
    "generic_fuse_smd_2410_fast",
    "generic_fuse_smd_2410_slow",
];

/// Standard output with `\n` line ends; the tool writes `\r\n` on Windows.
fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n")
}

/// Ids that `list` prints for the folder `library`.
fn listed(library: &Path) -> Vec<String> {
    let o = run(&["list", &library.to_string_lossy()]);
    assert!(o.status.success(), "{}", describe(&o));
    let id = |l: &str| l.split('\t').next().unwrap_or_default().to_owned();
    text(&o).lines().map(id).collect()
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("folder");
    for e in std::fs::read_dir(from).expect("folder").flatten() {
        let target = to.join(e.file_name());
        if e.path().is_dir() {
            copy(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).expect("copy");
        }
    }
}

#[test]
fn c1_every_family_is_listed_without_errors() {
    let o = run(&["check", "--deny-warnings", LIBRARY]);
    assert!(o.status.success(), "{}", describe(&o));
    let ids = listed(Path::new(LIBRARY));
    let fuses: Vec<&String> = ids.iter().filter(|i| i.contains("_fuse_")).collect();
    assert_eq!(fuses, FAMILIES);
}

#[test]
fn c12_a_missing_file_is_missing_in_the_list() {
    let dir = scratch_dir("fuse_c12");
    copy(Path::new(LIBRARY), &dir);
    let before = listed(&dir);
    let id = "generic_fuse_blade_mini";
    std::fs::remove_file(dir.join(format!("parts/protection/{id}.toml"))).expect("remove");
    let mut after = listed(&dir);
    let at = before.iter().position(|i| i == id).expect("listed before");
    after.insert(at, id.to_owned());
    assert_eq!(before, after);
}

#[test]
fn list_as_json_has_the_ratings_and_errors_have_codes() {
    let part = format!("{FIXTURES}/valid_fuse.toml");
    let o = run(&["list", "--format=json", &part]);
    let v: serde_json::Value = serde_json::from_str(&text(&o)).expect("JSON");
    assert_eq!(v[0]["id"], "generic_test_fuse");
    assert_eq!(v[0]["category"], "test/invalid");
    assert_eq!(v[0]["rating_a"], serde_json::json!([5, 10, 25]));

    let o = run(&["list", "no/such/folder"]);
    assert_eq!(o.status.code(), Some(1));
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(err.contains("error[E0002]: no part library here"), "{err}");
    assert_eq!(run(&["list"]).status.code(), Some(2));
}

/// C4 is the fixture of E0921: `c_th` of the 25 A row is halved.
#[test]
fn c4_every_fixture_gives_its_message() {
    let o = run(&["check", &format!("{FIXTURES}/valid_fuse.toml")]);
    assert!(text(&o).contains(" 0 errors"), "{}", describe(&o));
    let mut n = 0;
    for e in std::fs::read_dir(FIXTURES).expect("fixtures").flatten() {
        let path = e.path();
        if path.extension().is_some_and(|x| x == "expected") {
            let name = path.with_extension("toml");
            let name = name.file_name().expect("name").to_string_lossy();
            let part = format!("../crates/lohuwika-libcheck/tests/fixtures/fuse/{name}");
            let expected = format!("{FIXTURES}/{}", e.file_name().to_string_lossy());
            check_expected(&expected, &["check", &part]);
            n += 1;
        }
    }
    assert_eq!(n, 3);
}

const RATING: &str = "type = \"real\"\nunit = \"A\"\ndefault = 10\n";
const CHOICE: &str = "type = \"enum\"\nchoices = [\"10\", \"25\"]\ndefault = \"10\"\n";
const TEXT: &str = "type = \"string\"\ndefault = \"10\"\n";
const NO_NUMBER: &str =
    "error[E0005]: [fuse] needs the parameter `rating_a` of type `real` or `integer`";

/// Each change of the valid fixture gives exactly this error.
#[test]
fn wrong_tables_are_refused() {
    let dir = scratch_dir("fuse_tables");
    std::fs::create_dir_all(&dir).expect("folder");
    let valid = std::fs::read_to_string(format!("{FIXTURES}/valid_fuse.toml")).expect("part");
    let point = "multiple = 1.6\nt_min = 0.25\nt_max = 50\n";
    for (from, to, message) in [
        (
            "rating_a = 25\n",
            "rating_a = 10\n",
            "error[E0013]: rating 10 A is given twice",
        ),
        (
            "name = \"tempco\"",
            "name = \"other\"",
            "error[E0005]: [fuse] needs the parameter `tempco` with a number as default",
        ),
        // LoHuWiKa#371: the index of a choice would count as the rating.
        (RATING, CHOICE, NO_NUMBER),
        (RATING, TEXT, NO_NUMBER),
        (
            point,
            "multiple = 1.6\n",
            "error[E0005]: [[fuse.curve]] needs `t_min`, `t_max` or both",
        ),
        (
            point,
            "multiple = 1.6\nt_min = 60\nt_max = 50\n",
            "error[E0034]: `t_min` in [[fuse.curve]] is above `t_max`",
        ),
        (
            point,
            "multiple = 0\nt_max = 50\n",
            "error[E0033]: `multiple` (0) in [[fuse.curve]] must be positive",
        ),
        (
            "format_version = \"0.2\"",
            "format_version = \"0.1\"",
            "error[E0003]: `[fuse]` needs format_version `0.2`",
        ),
    ] {
        assert!(valid.contains(from), "{from}");
        let file = dir.join("part.toml");
        std::fs::write(&file, valid.replacen(from, to, 1)).expect("write");
        let o = run(&["check", &file.to_string_lossy()]);
        assert_eq!(o.status.code(), Some(1));
        assert!(text(&o).contains(message), "{message}\n{}", describe(&o));
    }
}

/// Folder with the valid fixture and `points.csv`; the bytes of the part.
fn points(name: &str, csv: &str) -> (PathBuf, Vec<u8>) {
    let dir = scratch_dir(name);
    std::fs::create_dir_all(&dir).expect("folder");
    let part = std::fs::read(format!("{FIXTURES}/valid_fuse.toml")).expect("part");
    std::fs::write(dir.join("part.toml"), &part).expect("write");
    std::fs::write(dir.join("points.csv"), csv).expect("write");
    (dir, part)
}

fn fitted(dir: &Path) -> Output {
    let [csv, part] = ["points.csv", "part.toml"].map(|f| dir.join(f));
    let [csv, part] = [csv.to_string_lossy(), part.to_string_lossy()];
    run(&["check", "--datasheet-points", &csv, &part])
}

/// The points are made here with a step by step integration, not with the closed solution of
/// the program.
#[test]
fn c13_known_values_come_back() {
    let part = std::fs::read_to_string(format!("{FIXTURES}/valid_fuse.toml")).expect("part");
    let row = part.split("rating_a = 10\nr_cold = ").nth(1).expect("row");
    let r_cold: f64 = row.lines().next().expect("value").parse().expect("number");
    let (r_th, c_th) = (150.0, 0.004);
    let rate = |amps: f64, t: f64| {
        (amps * amps * r_cold * (1.0 + 0.0039 * (t - 25.0)) - (t - 25.0) / r_th) / c_th
    };
    let time = |multiple: f64| {
        let (amps, h) = (multiple * 10.0, 1e-5);
        let (mut t, mut n) = (25.0, 0u32);
        while t < 419.5 {
            let middle = t + 0.5 * h * rate(amps, t);
            t += h * rate(amps, middle);
            n += 1;
            assert!(n < 10_000_000, "does not blow");
        }
        f64::from(n) * h
    };
    let mut csv = String::from("# own test points\nmultiple_in,t_blow_s\n");
    for k in [1.7, 2.0, 3.0, 5.0] {
        csv.push_str(&format!("{k},{}\n", time(k)));
    }
    let (dir, bytes) = points("fuse_c13", &csv);
    let o = fitted(&dir);
    assert!(o.status.success(), "{csv}{}", describe(&o));
    let text = text(&o);
    let value = |key: &str| -> f64 {
        let rest = text.split(&format!("{key} = ")).nth(1).expect("value");
        rest.split(' ')
            .next()
            .unwrap_or_default()
            .parse()
            .expect("number")
    };
    assert!((value("r_th") / r_th - 1.0).abs() < 0.01, "{text}");
    assert!((value("c_th") / c_th - 1.0).abs() < 0.01, "{text}");
    assert_eq!(std::fs::read(dir.join("part.toml")).expect("part"), bytes);
}

#[test]
fn c14_contradicting_points_are_refused() {
    let csv = "multiple_in,t_blow_s\n2,0.1\n2,100\n";
    let (dir, bytes) = points("fuse_c14", csv);
    let o = fitted(&dir);
    assert_eq!(o.status.code(), Some(1), "{}", describe(&o));
    let want = "error[E0921]: 'generic_test_fuse' 10 A misses curve point 2×I_N: blew at 3.162 s, ";
    assert!(text(&o).contains(want), "{}", describe(&o));
    assert_eq!(std::fs::read(dir.join("part.toml")).expect("part"), bytes);
}

/// LoHuWiKa#373 R5: E0921 of the curve in the file does not stop the fit, which can mend it. Any
/// other error does.
#[test]
fn t373_a_part_that_misses_its_curve_can_be_fitted() {
    let csv = "multiple_in,t_blow_s\n2,1\n5,0.05\n";
    let (dir, valid) = points("fuse_t373", csv);
    let good = fitted(&dir);
    assert!(good.status.success(), "{}", describe(&good));
    // The heat capacity does not go into the fit, only into the line that compares.
    let valid = String::from_utf8(valid).expect("UTF-8");
    let at = valid.find("rating_a = 10\n").expect("row");
    let row = at + valid[at..].find("c_th = ").expect("c_th");
    let end = row + valid[row..].find('\n').expect("line");
    let c_th: f64 = valid[row + 7..end].trim().parse().expect("number");
    let missed = format!("{}c_th = {}{}", &valid[..row], c_th / 100.0, &valid[end..]);
    let part = dir.join("part.toml");
    std::fs::write(&part, &missed).expect("write");
    let check = run(&["check", &part.to_string_lossy()]);
    assert_eq!(check.status.code(), Some(1));
    let errors = text(&check);
    let codes: Vec<&str> = errors.lines().filter(|l| l.contains("error[")).collect();
    assert!(!codes.is_empty(), "{errors}");
    assert!(codes.iter().all(|l| l.contains("error[E0921]")), "{errors}");
    let o = fitted(&dir);
    assert!(o.status.success(), "{}", describe(&o));
    let line = |o: &Output, key: &str| {
        let text = text(o);
        let line = text.lines().find(|l| l.starts_with(key)).expect("line");
        line.split(" (").next().unwrap_or_default().to_owned()
    };
    for key in ["r_th", "c_th"] {
        assert_eq!(line(&o, key), line(&good, key));
    }
    assert_eq!(std::fs::read_to_string(&part).expect("part"), missed);
    // Negative: another error in the same file stops the fit.
    let broken = missed.replacen("rating_a = 25\n", "rating_a = 10\n", 1);
    assert_ne!(broken, missed);
    std::fs::write(&part, broken).expect("write");
    let o = fitted(&dir);
    assert_eq!(o.status.code(), Some(1));
    let text = text(&o);
    assert!(
        text.contains("error[E0013]: rating 10 A is given twice"),
        "{text}"
    );
    assert!(!text.contains("r_th = "), "{text}");
}

#[test]
fn wrong_point_files_are_refused() {
    for (name, csv, message) in [
        (
            "head",
            "a,b\n1,2\n",
            "error[E0091]: the header must be `multiple_in,t_blow_s`",
        ),
        (
            "cell",
            "multiple_in,t_blow_s\n2,x\n",
            "error[E0091]: `2,x` is not two positive numbers",
        ),
        (
            "sign",
            "multiple_in,t_blow_s\n2,-1\n",
            "error[E0091]: `2,-1` is not two positive numbers",
        ),
        (
            "one",
            "multiple_in,t_blow_s\n2,1\n",
            "error[E0091]: the fit needs points at two different multiples",
        ),
        (
            "none",
            "multiple_in,t_blow_s\n",
            "error[E0091]: the fit needs points at two different multiples",
        ),
    ] {
        let (dir, _) = points(&format!("fuse_points_{name}"), csv);
        let o = fitted(&dir);
        assert_eq!(o.status.code(), Some(1), "{name}");
        assert!(text(&o).contains(message), "{name}: {}", describe(&o));
    }
    let resistor = format!("{LIBRARY}/parts/generic_resistor.toml");
    let (dir, _) = points("fuse_points_part", "multiple_in,t_blow_s\n2,1\n3,0.1\n");
    let csv = dir.join("points.csv");
    let o = run(&[
        "check",
        "--datasheet-points",
        &csv.to_string_lossy(),
        &resistor,
    ]);
    let want = "error[E0005]: --datasheet-points needs a part with `[fuse]`";
    assert!(text(&o).contains(want), "{}", describe(&o));
    let o = run(&["check", "--datasheet-points"]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn ambient_changes_the_time() {
    let e = FuseElement {
        rating_a: 10.0,
        r_cold: 0.0076,
        c_th: 0.004,
        r_th: 150.0,
        t_melt: 419.5,
        tempco: 0.0039,
    };
    let [cold, room, hot] = [-40.0, 25.0, 85.0].map(|ambient| e.t_blow(2.0, ambient));
    assert!(
        cold > room && room > hot && hot > 0.0,
        "{cold} {room} {hot}"
    );
    assert_eq!(e.t_blow(1.0, 500.0), 0.0);
}
