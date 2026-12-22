// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#103: modal analysis of a board. Checks of `tickets/.../eval.md` that need no binary:
//! Navier validation (C1, C2), free-free (C3, C12), mesh refinement (C4, C15), holes (C5, C6),
//! masses (C7, C8), outline (C11), material (C13). Boards are generated here.

use std::path::PathBuf;

use lohuwika_layout::mech::plate::Kind;
use lohuwika_layout::mech::{modal, ModalOptions, ModalOutcome, NO_SUPPORT_NOTICE};

/// FR-4 defaults of the ticket.
const E: f64 = 22e9;
const NU: f64 = 0.15;
const RHO: f64 = 1900.0;
const H: f64 = 1.6e-3;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lohuwika-mech-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("temp dir");
    d
}

const HEADER: &str = r#"(kicad_pcb
	(version 20260206)
	(generator "pcbnew")
	(general (thickness 1.6))
	(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user) (31 "F.CrtYd" user))
"#;

/// Rectangle `w x h` mm from (0, 0) as four lines plus `extra` items.
fn board(w: f64, h: f64, extra: &str) -> String {
    let l = |a: (f64, f64), b: (f64, f64)| {
        format!(
            "\t(gr_line (start {} {}) (end {} {}) (layer \"Edge.Cuts\") (stroke (width 0.05) (type default)))\n",
            a.0, a.1, b.0, b.1
        )
    };
    format!(
        "{HEADER}{}{}{}{}{extra})\n",
        l((0.0, 0.0), (w, 0.0)),
        l((w, 0.0), (w, h)),
        l((w, h), (0.0, h)),
        l((0.0, h), (0.0, 0.0))
    )
}

fn hole(r: &str, x: f64, y: f64) -> String {
    format!(
        "\t(footprint \"MountingHole:MountingHole_3.2mm_M3\" (layer \"F.Cu\") (at {x} {y})\n\t\t(property \"Reference\" \"{r}\" (at 0 0 0) (layer \"F.SilkS\"))\n\t\t(pad \"\" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers \"*.Cu\" \"*.Mask\")))\n"
    )
}

/// Part with a 10 x 10 mm courtyard; `mass` as board property if given.
fn part(r: &str, x: f64, y: f64, mass: Option<f64>) -> String {
    let m = mass.map_or(String::new(), |m| {
        format!("\t\t(property \"mass_g\" \"{m}\" (at 0 0 0) (layer \"F.Fab\"))\n")
    });
    format!(
        "\t(footprint \"Package_SO:SOIC-8\" (layer \"F.Cu\") (at {x} {y})\n\t\t(property \"Reference\" \"{r}\" (at 0 0 0) (layer \"F.SilkS\"))\n{m}\t\t(fp_rect (start -5 -5) (end 5 5) (layer \"F.CrtYd\") (stroke (width 0.05) (type default)))\n\t\t(pad \"1\" smd rect (at -2 0) (size 1 1) (layers \"F.Cu\")))\n"
    )
}

/// Pinned clamps on all four edges of the `w x h` rectangle: simply supported (Navier).
fn simply_supported(w: f64, h: f64) -> String {
    format!(
        "[[clamp]]\nfrom = [0, 0]\nto = [{w}, 0]\n\n[[clamp]]\nfrom = [{w}, 0]\nto = [{w}, {h}]\n\n\
         [[clamp]]\nfrom = [{w}, {h}]\nto = [0, {h}]\n\n[[clamp]]\nfrom = [0, {h}]\nto = [0, 0]\n"
    )
}

/// Write board and config, run with `modes` modes.
fn run(name: &str, pcb: &str, cfg: Option<&str>, modes: i64) -> ModalOutcome {
    try_run(name, pcb, cfg, modes).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn try_run(
    name: &str,
    pcb: &str,
    cfg: Option<&str>,
    modes: i64,
) -> Result<ModalOutcome, lohuwika_layout::LayoutError> {
    let d = dir(name);
    let b = d.join("board.kicad_pcb");
    std::fs::write(&b, pcb).expect("board");
    let mut o = ModalOptions::new(&b);
    o.modes = modes;
    if let Some(c) = cfg {
        let p = d.join("mech.toml");
        std::fs::write(&p, c).expect("config");
        o.config = Some(p);
    }
    let r = modal(&o);
    let _ = std::fs::remove_dir_all(&d);
    r
}

fn bending(o: &ModalOutcome) -> Vec<f64> {
    o.modes
        .iter()
        .filter(|m| m.kind == Kind::OutOfPlane)
        .map(|m| m.frequency_hz)
        .collect()
}

/// Navier frequencies of a simply supported `a x b` m plate, lowest `n`, with `e` in Pa.
fn navier(a: f64, b: f64, e: f64, n: usize) -> Vec<f64> {
    let d = e * H * H * H / (12.0 * (1.0 - NU * NU));
    let c = (d / (RHO * H)).sqrt() * std::f64::consts::PI / 2.0;
    let mut f: Vec<f64> = (1..=6)
        .flat_map(|m| (1..=6).map(move |k| (m as f64, k as f64)))
        .map(|(m, k)| c * (m * m / (a * a) + k * k / (b * b)))
        .collect();
    f.sort_by(f64::total_cmp);
    f.truncate(n);
    f
}

/// Helper of C1 and C2: every value within `pct` percent of its reference.
fn within(got: &[f64], want: &[f64], pct: f64) -> Result<(), String> {
    for (k, (g, w)) in got.iter().zip(want).enumerate() {
        let dev = (g - w).abs() / w * 100.0;
        if dev > pct {
            return Err(format!(
                "mode {}: {g:.3} Hz vs {w:.3} Hz ({dev:.2} %)",
                k + 1
            ));
        }
    }
    if got.len() < want.len() {
        return Err(format!("{} modes, {} wanted", got.len(), want.len()));
    }
    Ok(())
}

/// Helper of C4 and C15: change of the first frequency from mesh `h` to the finer mesh in
/// percent; error above `limit`.
fn refinement(coarse: f64, fine: f64, limit: f64) -> Result<f64, String> {
    let change = (coarse - fine).abs() / fine * 100.0;
    if change < limit {
        Ok(change)
    } else {
        Err(format!(
            "first frequency changes by {change:.3} % (limit {limit} %)"
        ))
    }
}

fn ss_first(element_mm: f64) -> f64 {
    let cfg = format!(
        "[mech]\nelement_mm = {element_mm}\n\n{}",
        simply_supported(100.0, 80.0)
    );
    bending(&run(
        &format!("ss{element_mm}"),
        &board(100.0, 80.0, ""),
        Some(&cfg),
        1,
    ))[0]
}

#[test]
fn c1_simply_supported_rectangle_matches_navier() {
    let o = run(
        "c1",
        &board(100.0, 80.0, ""),
        Some(&simply_supported(100.0, 80.0)),
        3,
    );
    let want = navier(0.1, 0.08, E, 3);
    // Hand check of the reference: f11 = (pi/2)(1/0.01 + 1/0.0064) sqrt(D/(rho h)) = 639.8 Hz.
    assert!((want[0] - 639.8).abs() < 0.5, "{want:?}");
    let got = bending(&o);
    assert_eq!(got.len(), 3, "{:?}", o.modes);
    within(&got, &want, 2.0).unwrap_or_else(|e| panic!("{e}; got {got:?}, want {want:?}"));
}

#[test]
fn c2_stiffness_ten_percent_too_high_is_detected() {
    let cfg = format!("[mech]\ne_gpa = 24.2\n\n{}", simply_supported(100.0, 80.0));
    let got = bending(&run("c2", &board(100.0, 80.0, ""), Some(&cfg), 3));
    let want = navier(0.1, 0.08, E, 3);
    let e = within(&got, &want, 2.0).expect_err("E 10 % too high must fail the 2 % check");
    assert!(e.starts_with("mode 1: "), "{e}");
    // The same run agrees with Navier for the E it used.
    within(&got, &navier(0.1, 0.08, 24.2e9, 3), 2.0).expect("Navier with E 24.2 GPa");
}

#[test]
fn c3_c12_free_free_plate_has_six_rigid_modes() {
    let o = run("c3", &board(100.0, 80.0, ""), None, 7);
    let f: Vec<f64> = o.modes.iter().map(|m| m.frequency_hz).collect();
    assert!(f[..6].iter().all(|x| *x <= 1.0), "{f:?}");
    assert!(f[6] > 100.0, "{f:?}");
    let kinds = |k: Kind| o.modes[..6].iter().filter(|m| m.kind == k).count();
    assert_eq!((kinds(Kind::OutOfPlane), kinds(Kind::InPlane)), (3, 3));
    assert!(
        o.notices.contains(&NO_SUPPORT_NOTICE.to_owned()),
        "{:?}",
        o.notices
    );
    assert_eq!(
        NO_SUPPORT_NOTICE,
        "notice: no supports; free-free modes (first 6 are rigid body)"
    );
}

#[test]
fn c12_supported_board_has_no_free_free_notice() {
    let o = run("c12n", &board(100.0, 80.0, &hole("H1", 5.0, 5.0)), None, 1);
    assert!(
        !o.notices.iter().any(|n| n.contains("no supports")),
        "{:?}",
        o.notices
    );
}

/// Medium: about 5 s (release, one thread), the 1.25 mm mesh has 5265 nodes.
mod speed_medium {
    use super::*;

    #[test]
    fn c4_halving_the_element_size_changes_f1_below_one_percent() {
        let (h, h2) = (ss_first(2.5), ss_first(1.25));
        let change = refinement(h, h2, 1.0).unwrap_or_else(|e| panic!("{e}"));
        assert!(change > 0.0, "the meshes must differ");
    }
}

#[test]
fn c15_doubled_element_size_shows_second_order_and_fails_the_limit() {
    let (f5, f10, f20) = (ss_first(5.0), ss_first(10.0), ss_first(20.0));
    // Bilinear elements: the error falls with h^2, so each doubling changes about 4 times more.
    let order = ((f20 - f10).abs() / (f10 - f5).abs()).log2();
    assert!(
        (1.5..2.5).contains(&order),
        "order {order}: {f5} {f10} {f20}"
    );
    let e = refinement(f20, f10, 1.0).expect_err("doubling to 20 mm must exceed 1 %");
    assert!(e.starts_with("first frequency changes by "), "{e}");
}

fn four_holes(support: &str) -> f64 {
    let pcb = board(
        100.0,
        80.0,
        &[
            hole("H1", 5.0, 5.0),
            hole("H2", 95.0, 5.0),
            hole("H3", 95.0, 75.0),
            hole("H4", 5.0, 75.0),
        ]
        .concat(),
    );
    let cfg: String = (1..=4)
        .map(|k| format!("[[hole]]\nref = \"H{k}\"\nsupport = \"{support}\"\n\n"))
        .collect();
    run(&format!("c5{support}"), &pcb, Some(&cfg), 1).modes[0].frequency_hz
}

#[test]
fn c5_fixed_holes_give_a_higher_first_frequency_than_pinned() {
    let (fixed, pinned) = (four_holes("fixed"), four_holes("pinned"));
    assert!(fixed > pinned, "fixed {fixed} pinned {pinned}");
    assert!(pinned > 1.0, "pinned holes hold the board: {pinned}");
}

#[test]
fn c6_hole_not_on_the_board_is_e1332() {
    let e = try_run(
        "c6",
        &board(100.0, 80.0, &hole("H1", 5.0, 5.0)),
        Some("[[hole]]\nref = \"H9\"\n"),
        1,
    )
    .expect_err("H9 is not on the board");
    assert_eq!((e.code, e.exit), ("E1332", 1));
    assert_eq!(e.to_string(), "error E1332: mounting hole 'H9' not found");
}

#[test]
fn c7_twenty_grams_in_the_middle_lower_the_first_frequency() {
    let ss = simply_supported(100.0, 80.0);
    let bare = run("c7a", &board(100.0, 80.0, ""), Some(&ss), 1);
    let pcb = board(100.0, 80.0, &part("U1", 50.0, 40.0, Some(20.0)));
    let heavy = run("c7b", &pcb, Some(&ss), 1);
    let (f0, f1) = (bare.modes[0].frequency_hz, heavy.modes[0].frequency_hz);
    assert!(f1 < f0, "{f1} !< {f0}");
    // Rough check: 20 g on a 24.3 g board at the antinode lowers f1 clearly.
    assert!(f1 < 0.8 * f0, "{f1} vs {f0}");
    assert!(heavy.notices.iter().all(|n| !n.starts_with("no mass")));
    // Config mass wins over the board property.
    let cfg = format!("{ss}\n[[mass]]\nref = \"U1\"\nmass_g = 0\n");
    let zero = run("c7c", &pcb, Some(&cfg), 1);
    assert!((zero.modes[0].frequency_hz - f0).abs() < 1e-9 * f0);
}

#[test]
fn c8_part_without_mass_is_listed() {
    let pcb = board(
        100.0,
        80.0,
        &[
            part("U3", 30.0, 30.0, None),
            part("U4", 60.0, 30.0, Some(1.0)),
        ]
        .concat(),
    );
    let o = run("c8", &pcb, Some(&simply_supported(100.0, 80.0)), 1);
    assert!(
        o.notices.contains(&"no mass for: U3".to_owned()),
        "{:?}",
        o.notices
    );
}

#[test]
fn c11_open_outline_is_e1330() {
    let open = board(100.0, 80.0, "").replacen(
        "\t(gr_line (start 0 80) (end 0 0) (layer \"Edge.Cuts\") (stroke (width 0.05) (type default)))\n",
        "",
        1,
    );
    let e = try_run("c11", &open, None, 1).expect_err("open outline");
    assert_eq!((e.code, e.exit), ("E1330", 1));
    assert_eq!(
        e.to_string(),
        "error E1330: board outline is not closed at (0.0000, 0.0000) mm"
    );
}

#[test]
fn c11_board_without_outline_is_e1330() {
    let e = try_run("c11b", &format!("{HEADER})\n"), None, 1).expect_err("no outline");
    assert_eq!(
        e.to_string(),
        "error E1330: board has no outline on Edge.Cuts"
    );
}

#[test]
fn c13_half_the_modulus_lowers_f1_by_root_two() {
    let ss = simply_supported(100.0, 80.0);
    let f22 = run("c13a", &board(100.0, 80.0, ""), Some(&ss), 1).modes[0].frequency_hz;
    let cfg = format!("[mech]\ne_gpa = 11\n\n{ss}");
    let f11 = run("c13b", &board(100.0, 80.0, ""), Some(&cfg), 1).modes[0].frequency_hz;
    let ratio = f22 / f11;
    assert!((ratio / 2f64.sqrt() - 1.0).abs() < 0.02, "ratio {ratio}");
}

#[test]
fn modes_out_of_range_is_e1331() {
    for n in [0, -1, 101] {
        let e = try_run("modes", &board(10.0, 10.0, ""), None, n).expect_err("bad --modes");
        assert_eq!((e.code, e.exit), ("E1331", 2));
        assert_eq!(e.to_string(), "error E1331: --modes must be 1..100");
    }
}

#[test]
fn heavy_part_gives_a_notice_only() {
    let pcb = board(20.0, 20.0, &part("U1", 10.0, 10.0, Some(1000.0)));
    let o = run("heavy", &pcb, None, 1);
    assert!(
        o.notices.iter().any(|n| n.starts_with(
            "notice: mass of U1 (1000.0000 g) is more than 100 times the board mass ("
        )),
        "{:?}",
        o.notices
    );
}

#[test]
fn cutout_and_arc_outline_are_read() {
    // Rounded corners (arcs) and a rectangular cutout: still a closed outline.
    let arcs = format!(
        "{HEADER}\t(gr_line (start 5 0) (end 95 0) (layer \"Edge.Cuts\"))\n\
         \t(gr_arc (start 95 0) (mid 98.535534 1.464466) (end 100 5) (layer \"Edge.Cuts\"))\n\
         \t(gr_line (start 100 5) (end 100 80) (layer \"Edge.Cuts\"))\n\
         \t(gr_line (start 100 80) (end 0 80) (layer \"Edge.Cuts\"))\n\
         \t(gr_line (start 0 80) (end 0 5) (layer \"Edge.Cuts\"))\n\
         \t(gr_arc (start 0 5) (mid 1.464466 1.464466) (end 5 0) (layer \"Edge.Cuts\"))\n\
         \t(gr_rect (start 40 30) (end 60 50) (layer \"Edge.Cuts\"))\n)\n"
    );
    let o = run("arcs", &arcs, Some(&simply_supported(100.0, 80.0)), 1);
    let elements = o
        .doc
        .get("mesh")
        .and_then(|m| m.get("elements"))
        .and_then(|v| v.as_f64());
    // 40 x 32 cells minus 8 x 8 cut out minus a few corner cells.
    let n = elements.expect("elements");
    assert!(
        n < (40.0 * 32.0 - 64.0) && n > 40.0 * 32.0 - 64.0 - 10.0,
        "{n}"
    );
}

#[test]
fn json_has_the_documented_fields() {
    let o = run("json", &board(100.0, 80.0, &hole("H1", 5.0, 5.0)), None, 2);
    for k in [
        "tool",
        "board",
        "board_sha256",
        "config",
        "config_sha256",
        "material",
        "mesh",
        "supports",
        "clamps",
        "masses",
        "no_mass",
        "board_mass_g",
        "total_mass_g",
        "modes",
        "notices",
    ] {
        assert!(o.doc.get(k).is_some(), "missing {k}");
    }
    let board_mass = o
        .doc
        .get("board_mass_g")
        .and_then(|v| v.as_f64())
        .expect("mass");
    // 100 x 80 x 1.6 mm FR-4 minus the drill of H1 (a few cells at most).
    assert!((board_mass - 24.32).abs() < 0.2, "{board_mass}");
}

/// Code, exit code and text of a run that fails; `{dir}` stands for its folder.
fn failure(name: &str, pcb: &str, cfg: &str) -> (&'static str, i32, String) {
    let folder = std::env::temp_dir().join(format!("lohuwika-mech-{}-{name}", std::process::id()));
    let e = try_run(name, pcb, Some(cfg), 1).expect_err(name);
    let place = format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR);
    (e.code, e.exit, e.to_string().replace(&place, "{dir}/"))
}

/// LoHuWiKa#003: E1334 names file, line and problem.
#[test]
fn invalid_config_is_e1334() {
    let pcb = board(20.0, 20.0, "");
    for (cfg, line, problem) in [
        (
            "[mech]\nnu = 0.5\n",
            2,
            "'nu' must be a number 0 <= nu < 0.5",
        ),
        ("[mech]\ne_gpa = 0\n", 2, "'e_gpa' must be a number > 0"),
        ("[mech]\n\nyoung = 1\n", 3, "unknown key 'young'"),
        ("[plate]\n", 1, "unknown key 'plate'"),
        (
            "[hole]\nref = \"H1\"\n",
            1,
            "'hole' must be an array of tables ([[hole]])",
        ),
        ("[[hole]]\nsupport = \"free\"\n", 1, "'ref' missing"),
        (
            "[[clamp]]\nfrom = [0, 0]\nto = [1, 0]\nsupport = \"free\"\n",
            4,
            "'support' must be 'fixed' or 'pinned'",
        ),
        (
            "[[clamp]]\nfrom = [0]\nto = [1, 0]\n",
            2,
            "'from' must be [x, y] in mm",
        ),
        ("[[mass]]\nref = \"U1\"\n", 1, "'mass_g' missing"),
        (
            "[[mass]]\nref = \"U1\"\nmass_g = -1\n",
            3,
            "'mass_g' must be a number >= 0",
        ),
        (
            "\n[[mass]]\nref = \"U9\"\nmass_g = 1\n",
            2,
            "part 'U9' not found",
        ),
    ] {
        let want = format!("error E1334: invalid config {{dir}}/mech.toml:{line}: {problem}");
        assert_eq!(failure("e1334", &pcb, cfg), ("E1334", 1, want), "{cfg}");
    }
    // The same keys with valid values run.
    let valid = "[mech]\nnu = 0.49\ne_gpa = 1\n\n[[clamp]]\nfrom = [0, 0]\nto = [0, 20]\n\
                 support = \"fixed\"\n\n[[mass]]\nref = \"U1\"\nmass_g = 0\n";
    let pcb = board(20.0, 20.0, &part("U1", 10.0, 10.0, None));
    assert_eq!(run("e1334-valid", &pcb, Some(valid), 1).modes.len(), 1);
}

#[test]
fn config_that_cannot_be_read_is_e1334() {
    let d = dir("e1334-gone");
    let b = d.join("board.kicad_pcb");
    std::fs::write(&b, board(20.0, 20.0, "")).expect("board");
    let gone = d.join("gone.toml");
    let reason = std::fs::read(&gone).expect_err("missing file");
    let mut o = ModalOptions::new(&b);
    o.config = Some(gone.clone());
    let e = modal(&o).expect_err("no config");
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(
        (e.code, e.exit, e.to_string()),
        (
            "E1334",
            1,
            format!(
                "error E1334: cannot read config '{}': {reason}",
                gone.display()
            )
        )
    );
}

/// LoHuWiKa#003: E1335 on both sides of the element size.
#[test]
fn mesh_limits_are_e1335() {
    let pcb = board(100.0, 80.0, "");
    let want = "error E1335: mesh has 800000 cells; raise element_mm (limit 200000)";
    assert_eq!(
        failure("e1335-fine", &pcb, "[mech]\nelement_mm = 0.1\n"),
        ("E1335", 1, want.to_owned())
    );
    // An L of 1 mm arms: the middle of the only cell is outside.
    let corners = [(0, 0), (40, 0), (40, 1), (1, 1), (1, 40), (0, 40)];
    let lines: String = (0..corners.len())
        .map(|k| {
            let ((ax, ay), (bx, by)) = (corners[k], corners[(k + 1) % corners.len()]);
            format!("\t(gr_line (start {ax} {ay}) (end {bx} {by}) (layer \"Edge.Cuts\"))\n")
        })
        .collect();
    let want = "error E1335: mesh has no elements; element_mm 40.0000 is too large for the board";
    assert_eq!(
        failure(
            "e1335-coarse",
            &format!("{HEADER}{lines})\n"),
            "[mech]\nelement_mm = 40\n"
        ),
        ("E1335", 1, want.to_owned())
    );
}

/// LoHuWiKa#003: a stiffness beyond the number range ends with E1336, not with numbers.
#[test]
fn stiffness_out_of_range_is_e1336() {
    let want = "error E1336: eigen solver failed: matrix not positive definite";
    assert_eq!(
        failure("e1336", &board(20.0, 20.0, ""), "[mech]\ne_gpa = 1e300\n"),
        ("E1336", 1, want.to_owned())
    );
}
