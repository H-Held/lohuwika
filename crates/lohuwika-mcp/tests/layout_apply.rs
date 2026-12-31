// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika layout decoupling --reference --apply` (LoHuWiKa#102, checks C1 to C13 of eval.md) with
//! the real program and a fake KiCad 10 PCB editor. Unix only: the fake uses a Unix socket.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

mod common;
mod pcb_fake;
mod sim_support;

use lohuwika_mcp::msg::Msg;
use pcb_fake::FakeBoard;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

const C4: &str = "c4c4c4c4-0000-4000-8000-000000000004";
const C5: &str = "c5c5c5c5-0000-4000-8000-000000000005";
/// The places of the reference layout: 6 mm left and right of U1 at (25, 20), turned by 90 degrees.
const AT_C4: &str = "(at 19 20 90)";
const AT_C5: &str = "(at 31 20 90)";
/// On the place of C5.
const U2: &str = "31 16.5 0";
const UNSAVED: &str = "error E1325: board has unsaved changes in KiCad; save or close it first\n";

fn footprint(name: &str, uuid: &str, at: &str, half: (f64, f64), pads: &str) -> String {
    let (w, h) = half;
    format!(
        "  (footprint \"own:{name}\" (layer \"F.Cu\") (uuid \"{uuid}\") (at {at})\n    \
         (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\"))\n    \
         (fp_rect (start -{w} -{h}) (end {w} {h}) (layer \"F.CrtYd\"))\n{pads}  )\n"
    )
}

fn pad(number: &str, x: f64, y: f64, net: &str) -> String {
    format!(
        "    (pad \"{number}\" smd rect (at {x} {y}) (size 1 1) (layers \"F.Cu\") (net \"{net}\"))\n"
    )
}

/// U1, and C4 and C5 4 mm away from their places; C4 has a track. `more` goes into the board.
fn board(more: &str) -> String {
    let u1 =
        pad("1", -3.0, -2.0, "VIN") + &pad("2", 3.0, -2.0, "VOUT") + &pad("3", -3.0, 2.0, "GND");
    let cap = |net: &str| pad("1", -1.0, 0.0, net) + &pad("2", 1.0, 0.0, "GND");
    let id = "01010101-0000-4000-8000-000000000001";
    [
        "(kicad_pcb (version 20260206) (generator \"test\")\n  (general (thickness 1.6))\n  \
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n",
        &footprint("U1", id, "25 20 0", (4.0, 3.0), &u1),
        &footprint("C4", C4, "19 24 0", (1.8, 0.9), &cap("VIN")),
        &footprint("C5", C5, "31 24 0", (1.8, 0.9), &cap("VOUT")),
        "  (segment (start 18 24) (end 18 30) (width 0.5) (layer \"F.Cu\") (net \"VIN\"))\n",
        more,
        "  (gr_rect (start 0 0) (end 50 45) (stroke (width 0.05) (type solid)) (layer \"Edge.Cuts\"))\n)\n",
    ]
    .concat()
}

fn u2() -> String {
    let id = "02020202-0000-4000-8000-000000000002";
    footprint("U2", id, U2, (2.0, 2.0), &pad("1", 0.0, 0.0, "GND"))
}

const CONFIG: &str = "[[ic]]\nref = \"U1\"\npart = \"buck.toml\"\n\
    [[decoupling]]\ncap = \"C4\"\nic = \"U1\"\nrole = \"in\"\n\
    [[decoupling]]\ncap = \"C5\"\nic = \"U1\"\nrole = \"out\"\n";
const PART: &str = "format_version = \"0.2\"\n[part]\nid = \"generic_test_buck\"\nname = \"Test\"\n\
    version = \"0.1.0\"\ncategory = \"power/buck\"\ndescription = \"Invented part.\"\n\
    author = \"The LoHuWiKa Authors\"\nlicense = \"CC-BY-4.0\"\nquality = \"draft\"\n\
    [part.source]\nkind = \"estimate\"\ntitle = \"Test\"\n\
    [[pins]]\nname = \"p\"\nrole = \"analog\"\n[[pins]]\nname = \"n\"\nrole = \"analog\"\n\
    [reference_layout.source]\ntitle = \"Test note\"\nrevision = \"A\"\nsection = \"1\"\n\
    [[reference_layout.roles]]\nrole = \"in\"\npin = \"1\"\noffset_mm = [-6.0, 0.0]\n\
    rotation_deg = 90\nmax_distance_mm = 1.0\n\
    [[reference_layout.roles]]\nrole = \"out\"\npin = \"2\"\noffset_mm = [6.0, 0.0]\n\
    rotation_deg = 90\nmax_distance_mm = 1.0\n\
    [model]\nkind = \"primitive\"\nelement = \"R\"\nnodes = [\"p\", \"n\"]\nparams = { r = 1000 }\n";

struct Setup {
    project: PathBuf,
    board: PathBuf,
    fake: FakeBoard,
}

struct Ran {
    code: i32,
    out: String,
    err: String,
}

impl Setup {
    /// Project folder with the board `text`, open in the fake KiCad.
    fn new(name: &str, text: &str) -> Self {
        let dir = common::temp_dir(name);
        let project = dir.join("prj");
        std::fs::create_dir_all(&project).unwrap();
        let board = project.join("demo.kicad_pcb");
        std::fs::write(&board, text).unwrap();
        std::fs::write(project.join("lohuwika-layout.toml"), CONFIG).unwrap();
        std::fs::write(project.join("buck.toml"), PART).unwrap();
        let fake = FakeBoard::start(&dir, &project);
        {
            let mut st = fake.state.lock().unwrap();
            st.file = Some(board.clone());
            let r1 = st.items[0].clone();
            // C4 and C5 of the file as KiCad has them.
            for (id, x) in [(C4, 19), (C5, 31)] {
                let mut m = Msg::parse(&r1.1).unwrap();
                let text = |s: &str| {
                    let mut k = Msg::default();
                    k.set_string(1, s);
                    k
                };
                m.set_msg(1, &text(id));
                let mut at = Msg::default();
                at.set_int64(1, x * 1_000_000);
                at.set_int64(2, 24_000_000);
                m.set_msg(2, &at);
                m.set_msg(3, &Msg::default());
                st.items.push((r1.0.clone(), m.encode()));
            }
        }
        Self {
            project,
            board,
            fake,
        }
    }

    fn run(&self, args: &[&str]) -> Ran {
        let out = Command::new(sim_support::real_lohuwika())
            .args(["layout", "decoupling"])
            .arg(&self.board)
            .args(args)
            .env("KICAD_API_SOCKET", &self.fake.path)
            .output()
            .unwrap();
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        Ran {
            code: out.status.code().unwrap(),
            out: text(out.stdout),
            err: text(out.stderr),
        }
    }

    /// Answer as JSON.
    fn json(&self, args: &[&str]) -> Value {
        let r = self.run(&[args, &["--json"]].concat());
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        serde_json::from_str(&r.out).unwrap()
    }

    fn text(&self) -> String {
        std::fs::read_to_string(&self.board).unwrap()
    }

    fn backups(&self) -> Vec<PathBuf> {
        let all = std::fs::read_dir(&self.project).unwrap();
        let mut found: Vec<PathBuf> = all.map(|e| e.unwrap().path()).collect();
        found.retain(|p| p.to_string_lossy().contains(".bak-"));
        found
    }

    /// Board file and KiCad as before, no copy.
    fn unchanged(&self, text: &str) {
        assert_eq!(self.text(), text);
        assert_eq!(self.backups(), Vec::<PathBuf>::new());
        assert_eq!(self.fake.writes(), Vec::<String>::new());
    }
}

fn messages(v: &Value, kind: &str) -> Vec<String> {
    let all = v["findings"].as_array().unwrap().iter();
    let of_kind = all.filter(|f| f["kind"] == kind);
    of_kind
        .map(|f| f["message"].as_str().unwrap().to_owned())
        .collect()
}

const APPLY: [&str; 2] = ["--reference", "--apply"];
const DRY: [&str; 3] = ["--reference", "--apply", "--dry-run"];

#[test]
fn c1_c2_c6_both_capacitors_go_to_their_places() {
    let before = board("");
    let s = Setup::new("apply-c1", &before);
    let r = s.run(&APPLY);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert_eq!(
        r.out.lines().last(),
        Some("apply: 2 moved, 0 blocked, 0 deviations left")
    );
    // Only the two places changed.
    let want = before
        .replace("(at 19 24 0)", AT_C4)
        .replace("(at 31 24 0)", AT_C5);
    assert_eq!(s.text(), want);
    let backups = s.backups();
    assert_eq!(backups.len(), 1);
    assert_eq!(std::fs::read_to_string(&backups[0]).unwrap(), before);
    let name = backups[0].file_name().unwrap().to_str().unwrap();
    let stamp = name.strip_prefix("demo.kicad_pcb.bak-").unwrap();
    let (day, time) = stamp.split_once('-').unwrap();
    let digits = |t: &str| t.chars().all(|c| c.is_ascii_digit());
    assert!(day.len() == 8 && time.len() == 6 && digits(day) && digits(time));
    // One undo step per capacitor.
    assert_eq!(s.fake.state.lock().unwrap().commits.len(), 2);
    // Again: nothing to do, no second copy.
    let r = s.run(&APPLY);
    assert_eq!(r.code, 0);
    assert_eq!(
        r.out.lines().last(),
        Some("apply: 0 moved, 0 blocked, 0 deviations left")
    );
    assert_eq!((s.text(), s.backups()), (want, backups));
}

#[test]
fn c3_no_backup_no_change() {
    use std::os::unix::fs::PermissionsExt;
    let before = board("");
    let s = Setup::new("apply-c3", &before);
    let mode =
        |m| std::fs::set_permissions(&s.project, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o555);
    // The administrator may write everywhere.
    let writable = std::fs::write(s.project.join("probe"), "").is_ok();
    let r = s.run(&APPLY);
    mode(0o755);
    assert!(!writable, "this test does not work as administrator");
    let start = format!(
        "error E1326: cannot write backup '{}.bak-",
        s.board.display()
    );
    assert!(r.err.starts_with(&start), "{}", r.err);
    assert!(
        r.err.ends_with("': Permission denied (os error 13)\n"),
        "{}",
        r.err
    );
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    s.unchanged(&before);
}

#[test]
fn c4_dry_run_only_lists() {
    let before = board("");
    let s = Setup::new("apply-c4", &before);
    let v = s.json(&DRY);
    let place = |x: f64, y: f64, deg: f64| json!({"x_mm": x, "y_mm": y, "rotation_deg": deg});
    assert_eq!(
        v["results"]["apply"],
        json!({
            "dry_run": true, "blocked": 0, "deviations_left": 2,
            "moves": [
                {"name": "U1:in", "cap": "C4", "from": place(19.0, 24.0, 0.0), "to": place(19.0, 20.0, 90.0)},
                {"name": "U1:out", "cap": "C5", "from": place(31.0, 24.0, 0.0), "to": place(31.0, 20.0, 90.0)},
            ],
        })
    );
    let r = s.run(&DRY);
    let last = "apply: 2 to move, 0 blocked, nothing changed (--dry-run)";
    assert_eq!((r.code, r.out.lines().last()), (0, Some(last)));
    assert!(r.out.contains("cap: C4"), "{}", r.out);
    s.unchanged(&before);
    // No KiCad needed.
    assert_eq!(s.fake.seen(), Vec::<String>::new());
}

#[test]
fn c5_c11_c12_a_place_that_is_not_free() {
    let before = board(&u2());
    let s = Setup::new("apply-c5", &before);
    let v = s.json(&APPLY);
    assert_eq!(
        messages(&v, "reference_apply_blocked"),
        ["reference_apply_blocked: C5: courtyard collision with U2"]
    );
    assert_eq!(s.text(), before.replace("(at 19 24 0)", AT_C4));
    let s = Setup::new("apply-c12", &before);
    let r = s.run(&APPLY);
    assert_eq!(
        r.out.lines().last(),
        Some("apply: 1 moved, 1 blocked, 1 deviations left")
    );
    // C11: next to it is free.
    let free = before.replace("(at 31 16.5 0)", "(at 31 16.2 0)");
    let s = Setup::new("apply-c11", &free);
    let v = s.json(&APPLY);
    assert_eq!(
        messages(&v, "reference_apply_blocked"),
        Vec::<String>::new()
    );
    assert!(s.text().contains(AT_C5));
}

#[test]
fn c7_c13_tracks_that_have_to_be_routed_again() {
    let s = Setup::new("apply-c7", &board(""));
    let v = s.json(&APPLY);
    // C5 has no track.
    assert_eq!(messages(&v, "reroute_needed"), ["reroute_needed: C4"]);
}

#[test]
fn c8_unsaved_changes() {
    let before = board("");
    let s = Setup::new("apply-c8", &before);
    {
        // Someone moved C5 in KiCad and did not save.
        let mut st = s.fake.state.lock().unwrap();
        let item = st.items.last_mut().unwrap();
        let mut m = Msg::parse(&item.1).unwrap();
        let mut at = Msg::default();
        at.set_int64(1, 33_000_000);
        at.set_int64(2, 24_000_000);
        m.set_msg(2, &at);
        item.1 = m.encode();
    }
    let r = s.run(&APPLY);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (1, "", UNSAVED));
    s.unchanged(&before);
}

#[test]
fn c9_wrong_options() {
    let before = board("");
    let s = Setup::new("apply-c9", &before);
    for (args, text) in [
        (
            &["--apply"][..],
            "lohuwika: error: --apply needs --reference",
        ),
        (
            &["--dry-run", "--reference"],
            "lohuwika: error: --dry-run needs --apply",
        ),
        (
            &["--reference", "--apply", "--assign", "C4:U1"],
            "lohuwika: error: --apply does not work with --assign",
        ),
    ] {
        let r = s.run(args);
        assert_eq!((r.code, r.out.as_str()), (2, ""));
        assert_eq!(r.err.lines().next(), Some(text));
    }
    s.unchanged(&before);
}

#[test]
fn c10_dry_run_with_a_blocked_move() {
    let before = board(&u2());
    let s = Setup::new("apply-c10", &before);
    let v = s.json(&DRY);
    assert_eq!(
        messages(&v, "reference_apply_blocked"),
        ["reference_apply_blocked: C5: courtyard collision with U2"]
    );
    assert_eq!(v["results"]["apply"]["blocked"], 1);
    s.unchanged(&before);
}

#[test]
fn other_reasons_to_stay() {
    let whole = "(start 0 0) (end 50 45)";
    let uuid = format!("(uuid \"{C5}\")");
    for (name, from, to, reason) in [
        (
            "edge",
            whole,
            "(start 0 0) (end 31.8 45)",
            "outside the board outline",
        ),
        (
            "locked",
            uuid.as_str(),
            &format!("(locked yes) {uuid}"),
            "the footprint is locked",
        ),
        ("uuid", uuid.as_str(), "", "the footprint has no UUID"),
    ] {
        let text = board("");
        assert_eq!(text.matches(from).count(), 1);
        let s = Setup::new(&format!("apply-{name}"), &text.replace(from, to));
        let v = s.json(&DRY);
        let want = [format!("reference_apply_blocked: C5: {reason}")];
        assert_eq!(messages(&v, "reference_apply_blocked"), want);
        assert_eq!(v["results"]["apply"]["moves"].as_array().unwrap().len(), 1);
    }
}

/// C4 stays because of U2, so its old place is not free for C5.
#[test]
fn one_that_stays_blocks_the_next() {
    let text = board(&u2().replace("(at 31 16.5 0)", "(at 19 16.5 0)"))
        .replace("(at 19 24 0)", "(at 31 20 0)");
    let s = Setup::new("apply-chain", &text);
    let v = s.json(&DRY);
    assert_eq!(
        messages(&v, "reference_apply_blocked"),
        [
            "reference_apply_blocked: C4: courtyard collision with U2",
            "reference_apply_blocked: C5: courtyard collision with C4"
        ]
    );
    // Without U2 both move.
    let s = Setup::new(
        "apply-chain-free",
        &board("").replace("(at 19 24 0)", "(at 31 20 0)"),
    );
    let v = s.json(&DRY);
    assert_eq!(v["results"]["apply"]["moves"].as_array().unwrap().len(), 2);
}

fn needs_kicad(board: &Path, why: &str) -> String {
    format!(
        "error E1327: --apply needs '{}' open in KiCad: {why}\n",
        board.display()
    )
}

#[test]
fn e1327_the_board_is_not_open() {
    let before = board("");
    let s = Setup::new("apply-closed", &before);
    let other = s.project.join("other.kicad_pcb");
    std::fs::write(&other, &before).unwrap();
    let mine = Setup {
        board: other.clone(),
        ..s
    };
    let r = mine.run(&APPLY);
    let why = format!(
        "KiCad has '{}' open",
        mine.project.join("demo.kicad_pcb").display()
    );
    assert_eq!((r.code, r.err), (1, needs_kicad(&other, &why)));
    mine.unchanged(&before);
    // No board at all.
    mine.fake.state.lock().unwrap().doc = None;
    let r = mine.run(&APPLY);
    let none = lohuwika_mcp::board::NO_DOCUMENT;
    assert_eq!((r.code, r.err), (1, needs_kicad(&other, none)));
    mine.unchanged(&before);
}

#[test]
fn e1328_kicad_refuses() {
    let before = board("");
    let s = Setup::new("apply-refused", &before);
    // The second capacitor is not in KiCad.
    s.fake.state.lock().unwrap().items.pop();
    let r = s.run(&APPLY);
    let text = format!(
        "error E1328: cannot move C5: {}; 1 moved in KiCad, not saved: undo them there with Ctrl+Z\n",
        lohuwika_mcp::board::NOT_PRESENT
    );
    assert_eq!((r.code, r.err), (1, text));
    assert_eq!(s.text(), before);
    // Saving does not work.
    let s = Setup::new("apply-no-save", &before);
    s.fake.state.lock().unwrap().no_save = true;
    let r = s.run(&APPLY);
    let copy = s.backups().remove(0);
    let text = format!(
        "error E1328: KiCad did not save the board: the file is read-only; the capacitors are moved \
         there, the board before is in '{}'\n",
        copy.display()
    );
    assert_eq!((r.code, r.err), (1, text));
    assert_eq!(s.text(), before);
    assert_eq!(std::fs::read_to_string(copy).unwrap(), before);
}
