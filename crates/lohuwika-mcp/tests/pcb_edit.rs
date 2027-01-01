// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! PCB edit tools against a fake KiCad 10 PCB editor (LoHuWiKa#022, checks C1 to C17 of
//! eval.md). Unix only: the fake server uses a Unix socket. "Ctrl+Z" is the fake's undo
//! stack (one entry per commit); the run against a real KiCad is LoHuWiKa#334.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

mod common;
mod pcb_fake;

use common::{error, result, temp_dir};
use lohuwika_mcp::board::{self, Board};
use lohuwika_mcp::msg::Msg;
use lohuwika_mcp::pcb_edit;
use pcb_fake::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const LIB: &str = "Resistor_SMD:R_0603_1608Metric";
const LIB_ID_PARTS: &str =
    "library and footprint in 'lib_id' must not contain '/', '\\', '..' or ':'";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Test folder, project with an `fp-lib-table` for the test library, fake board, command.
fn setup(name: &str) -> (PathBuf, FakeBoard, Command) {
    let d = temp_dir(name);
    let prj = d.join("prj");
    std::fs::create_dir_all(&prj).unwrap();
    std::fs::write(
        prj.join("fp-lib-table"),
        format!(
            "(fp_lib_table (version 7)\n  (lib (name \"Resistor_SMD\")(type \"KiCad\")(uri \"{}\")(options \"\")(descr \"\")))\n",
            fixtures().join("footprints/Resistor_SMD.pretty").display()
        ),
    )
    .unwrap();
    let fake = FakeBoard::start(&d, &prj);
    let mut c = common::mcp_command(&d);
    c.env("KICAD_API_SOCKET", &fake.path)
        .env("KICAD_CONFIG_HOME", d.join("cfg"))
        .env("KICAD10_FOOTPRINT_DIR", d.join("no-libs"));
    (d, fake, c)
}

/// Session `--allow read,edit --confirm off`, requests of the start cleared.
fn edit_session(c: Command, fake: &FakeBoard) -> Mcp {
    let s = Mcp::start(c, &["--allow", "read,edit", "--confirm", "off"]);
    s.err_value("lohuwika-mcp: LoHuWiKa: ");
    fake.clear();
    s
}

fn m(bytes: &[u8]) -> Msg {
    Msg::parse(bytes).unwrap()
}

fn sub(msg: &Msg, path: &[u32]) -> Msg {
    let mut cur = msg.clone();
    for n in path {
        cur = cur.msg(*n).unwrap().unwrap_or_default();
    }
    cur
}

fn xy(v: &Msg) -> (i64, i64) {
    (v.int64(1), v.int64(2))
}

fn mm(x: f64) -> i64 {
    (x * 1e6).round() as i64
}

/// Children `(type, msg)` of a footprint item.
fn children(fp: &[u8]) -> Vec<(String, Msg)> {
    sub(&m(fp), &[6])
        .msgs(11)
        .unwrap()
        .iter()
        .map(|a| {
            let i = board::Item::from_any(&a.encode()).unwrap();
            (i.type_name, i.msg)
        })
        .collect()
}

fn footprint(fake: &FakeBoard, uuid: &str) -> board::Item {
    let (t, b) = fake.item(uuid).unwrap();
    board::Item {
        type_name: t,
        msg: m(&b),
    }
}

fn find_ref(fake: &FakeBoard, r: &str) -> Vec<board::Item> {
    fake.items()
        .into_iter()
        .map(|(t, b)| board::Item {
            type_name: t,
            msg: m(&b),
        })
        .filter(|i| i.reference().as_deref() == Some(r))
        .collect()
}

#[test]
fn request_bytes_match_protoc() {
    let bx = board_fixture();
    let b = Board {
        document: bx["doc_demo"].clone(),
        file_name: "demo.kicad_pcb".into(),
        project_dir: "/fixture/demo".into(),
    };
    let id = commit_id(1);
    assert_eq!(
        board::open_documents_request(),
        bx["get_open_documents_pcb"]
    );
    assert_eq!(board::begin_commit(&b), bx["begin_commit_demo"]);
    assert_eq!(
        board::end_commit(&b, &id, board::CMA_COMMIT, "lohuwika-mcp: pcb_add_via"),
        bx["end_commit_demo"]
    );
    assert_eq!(
        board::end_commit(&b, &id, board::CMA_DROP, ""),
        bx["end_commit_drop_demo"]
    );
    assert_eq!(
        board::items_by_id_request(&b, &[TRACK_GND.into()]),
        bx["get_items_by_id_demo"]
    );
    assert_eq!(
        board::items_request_by_type(&b, &[board::KOT_PCB_FOOTPRINT]),
        bx["get_items_footprints_demo"]
    );
    assert_eq!(board::nets_request(&b), bx["get_nets_demo"]);
    assert_eq!(
        board::delete_request(&b, &[TRACK_GND.into()]),
        bx["delete_items_demo"]
    );
    let t = pcb_edit::track_item(
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
        (10.0, -5.5),
        (20.0, -5.5),
        0.3,
        4,
        "GND",
    );
    assert_eq!(t.msg.encode(), bx["track_new"]);
    let v = pcb_edit::via_item(
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
        (70.0, 40.0),
        0.6,
        0.3,
        "VCC",
    );
    assert_eq!(v.msg.encode(), bx["via_new"]);
    // A wrong value is detected: the comparison is not trivially true.
    let w = pcb_edit::via_item(
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
        (70.0, 40.0),
        0.6,
        0.31,
        "VCC",
    );
    assert_ne!(w.msg.encode(), bx["via_new"]);
}

#[test]
fn protoc_items_decode() {
    let bx = board_fixture();
    let fp = board::Item {
        type_name: board::types::FOOTPRINT.into(),
        msg: m(&bx["fp_r1"]),
    };
    assert_eq!(fp.uuid(), R1);
    assert_eq!(fp.reference().as_deref(), Some("R1"));
    assert!(!fp.locked());
    assert_eq!(lohuwika_mcp::footprint::placement(&fp), (50.0, 50.0, 0.0));
    let r2 = board::Item {
        type_name: board::types::FOOTPRINT.into(),
        msg: m(&bx["fp_r2_locked"]),
    };
    assert!(r2.locked());
    let t = board::Item {
        type_name: board::types::TRACK.into(),
        msg: m(&bx["track_locked"]),
    };
    assert!(t.locked());
    let r = m(&bx["nets_demo"]);
    let names: Vec<String> = r.msgs(1).unwrap().iter().map(|n| n.string(2)).collect();
    assert_eq!(names, ["GND", "VCC"]);
    let d = sub(&m(&bx["open_documents_demo"]), &[1]);
    assert_eq!(d.string(4), "demo.kicad_pcb");
    assert_eq!(sub(&d, &[5]).string(2), "/fixture/demo");
}

#[test]
fn c1_place_footprint() {
    let (_d, fake, c) = setup("pcb-c1");
    let mut s = edit_session(c, &fake);
    let a = s.call(
        "pcb_place_footprint",
        json!({"lib_id": LIB, "ref": "R99", "x_mm": 50, "y_mm": 50}),
    );
    let r = result(&a);
    assert_eq!(r["commit_id"], commit_id(1));
    assert_eq!(r["changed"], json!([]));
    assert_eq!(r["deleted"], json!([]));
    assert_eq!(r["not_transferred"], json!([]));
    let uuid = r["created"][0].as_str().unwrap();
    let fp = footprint(&fake, uuid);
    assert_eq!(fp.reference().as_deref(), Some("R99"));
    assert_eq!(lohuwika_mcp::footprint::placement(&fp), (50.0, 50.0, 0.0));
    assert_eq!(fp.msg.uint(4), 3, "F.Cu");
    let lid = sub(&fp.msg, &[6, 1]);
    assert_eq!(
        (lid.string(1), lid.string(2)),
        ("Resistor_SMD".into(), "R_0603_1608Metric".into())
    );
    let ch = children(&fake.item(uuid).unwrap().1);
    let pads: Vec<(String, (i64, i64))> = ch
        .iter()
        .filter(|(t, _)| t == board::types::PAD)
        .map(|(_, p)| (p.string(3), xy(&sub(p, &[7]))))
        .collect();
    assert_eq!(
        pads,
        [
            ("1".into(), (mm(49.175), mm(50.0))),
            ("2".into(), (mm(50.825), mm(50.0)))
        ]
    );
    assert_eq!(
        ch.iter().filter(|(t, _)| t == board::types::SHAPE).count(),
        4
    );
    assert!(ch.iter().any(|(t, _)| t == board::types::MODEL));
    assert_eq!(
        xy(&sub(&fp.msg, &[7, 3, 2, 2])),
        (mm(50.0), mm(48.57)),
        "reference text at the footprint"
    );
    assert_eq!(
        fake.state.lock().unwrap().commits,
        ["lohuwika-mcp: pcb_place_footprint"]
    );
    s.finish();
}

#[test]
fn c1_place_on_the_back_turned() {
    let (_d, fake, c) = setup("pcb-c1b");
    let mut s = edit_session(c, &fake);
    let a = s.call(
        "pcb_place_footprint",
        json!({"lib_id": LIB, "ref": "R98", "x_mm": 10, "y_mm": 20, "rotation": 90, "layer": "B.Cu"}),
    );
    let uuid = result(&a)["created"][0].as_str().unwrap().to_owned();
    let fp = footprint(&fake, &uuid);
    assert_eq!(fp.msg.uint(4), 34, "B.Cu");
    assert_eq!(lohuwika_mcp::footprint::placement(&fp), (10.0, 20.0, 90.0));
    let ch = children(&fake.item(&uuid).unwrap().1);
    let pad1 = ch
        .iter()
        .find(|(t, p)| t == board::types::PAD && p.string(3) == "1")
        .unwrap();
    // Local (-0.825, 0): mirrored (y), then turned by 90 deg: (0, 0.825).
    assert_eq!(xy(&sub(&pad1.1, &[7])), (mm(10.0), mm(20.825)));
    let layers = lohuwika_mcp::proto::get_uints(
        &lohuwika_mcp::proto::fields(&sub(&pad1.1, &[6]).encode()).unwrap(),
        2,
    )
    .unwrap();
    assert_eq!(layers, [34, 41, 37], "B.Cu, B.Mask, B.Paste");
    assert_eq!(sub(&fp.msg, &[7, 3]).uint(3), 39, "reference on B.SilkS");
    s.finish();
}

#[test]
fn c1_unknown_footprint_and_bad_arguments() {
    let (_d, fake, c) = setup("pcb-c1n");
    let mut s = edit_session(c, &fake);
    let before = fake.items();
    let a = s.call(
        "pcb_place_footprint",
        json!({"lib_id": "Nope:X", "ref": "R5", "x_mm": 1, "y_mm": 1}),
    );
    assert_eq!(
        error(&a),
        (
            -32011,
            "footprint 'Nope:X' not found: library 'Nope' is not in fp-lib-table".into()
        )
    );
    assert_eq!(a["error"]["data"]["error"], "edit_refused");
    let a = s.call(
        "pcb_place_footprint",
        json!({"lib_id": "Resistor_SMD:R_9999", "ref": "R5", "x_mm": 1, "y_mm": 1}),
    );
    let (code, text) = error(&a);
    assert_eq!(code, -32011);
    assert!(
        text.starts_with("footprint 'Resistor_SMD:R_9999' not found: no file ")
            && text.ends_with("R_9999.kicad_mod"),
        "{text}"
    );
    for (args, msg) in [
        (
            json!({"lib_id": "NoColon", "ref": "R5", "x_mm": 1, "y_mm": 1}),
            "argument 'lib_id' must be <library>:<footprint>",
        ),
        (
            // LoHuWiKa#351: no way out of the library folder, and no word about the path.
            json!({"lib_id": "Resistor_SMD:../../x", "ref": "R5", "x_mm": 1, "y_mm": 1}),
            LIB_ID_PARTS,
        ),
        (
            json!({"lib_id": "Resistor_SMD:..\\\\x", "ref": "R5", "x_mm": 1, "y_mm": 1}),
            LIB_ID_PARTS,
        ),
        (
            json!({"lib_id": "../Resistor_SMD:x", "ref": "R5", "x_mm": 1, "y_mm": 1}),
            LIB_ID_PARTS,
        ),
        (
            json!({"lib_id": "Resistor_SMD:/etc/x", "ref": "R5", "x_mm": 1, "y_mm": 1}),
            LIB_ID_PARTS,
        ),
        (
            json!({"lib_id": "C:Resistor_SMD:x", "ref": "R5", "x_mm": 1, "y_mm": 1}),
            LIB_ID_PARTS,
        ),
        (
            json!({"lib_id": LIB, "ref": "R5", "x_mm": 1, "y_mm": 1, "layer": "In1.Cu"}),
            "argument 'layer' must be F.Cu or B.Cu",
        ),
        (
            json!({"lib_id": LIB, "ref": " ", "x_mm": 1, "y_mm": 1}),
            "argument 'ref' must not be empty",
        ),
        (
            json!({"lib_id": LIB, "ref": "R5", "x_mm": 5000, "y_mm": 1}),
            "argument 'x_mm' is out of range (-2000 to 2000 mm)",
        ),
    ] {
        assert_eq!(
            error(&s.call("pcb_place_footprint", args)),
            (-32602, msg.into())
        );
    }
    assert_eq!(fake.writes(), Vec::<String>::new());
    assert_eq!(fake.items(), before);
    s.finish();
}

#[test]
fn c2_move_unknown_uuid() {
    let (_d, fake, c) = setup("pcb-c2");
    let mut s = edit_session(c, &fake);
    let before = fake.items();
    let a = s.call(
        "pcb_move_item",
        json!({"uuid": "99999999-9999-4999-8999-999999999999", "x_mm": 1, "y_mm": 2}),
    );
    assert_eq!(
        error(&a),
        (
            -32011,
            "the requested item ID is not present in the given document".into()
        )
    );
    assert_eq!(fake.writes(), Vec::<String>::new());
    assert_eq!(fake.items(), before);
    s.finish();
}

#[test]
fn c3_add_track_and_one_undo() {
    let (_d, fake, c) = setup("pcb-c3");
    let mut s = edit_session(c, &fake);
    let before = fake.items();
    let a = s.call(
        "pcb_add_track",
        json!({"net": "GND", "layer": "F.Cu", "width_mm": 0.25,
               "points": [[10, 10], [20, 10], [20, 20.5]]}),
    );
    let r = result(&a);
    let created: Vec<String> = r["created"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(created.len(), 2, "two segments");
    let t = m(&fake.item(&created[1]).unwrap().1);
    assert_eq!(xy(&sub(&t, &[2])), (mm(20.0), mm(10.0)));
    assert_eq!(xy(&sub(&t, &[3])), (mm(20.0), mm(20.5)));
    assert_eq!(sub(&t, &[4]).int64(1), 250_000);
    assert_eq!(sub(&t, &[7]).string(2), "GND");
    fake.undo();
    assert_eq!(fake.items(), before, "one undo removes the whole call");
    s.finish();
}

#[test]
fn c4_one_commit_per_call() {
    let (_d, fake, c) = setup("pcb-c4");
    let mut s = edit_session(c, &fake);
    let a = s.call(
        "pcb_add_via",
        json!({"net": "VCC", "x_mm": 30, "y_mm": 30, "diameter_mm": 0.6, "drill_mm": 0.3}),
    );
    result(&a);
    assert_eq!(fake.writes(), ["BeginCommit", "CreateItems", "EndCommit"]);
    let seen = fake.seen();
    let begin = seen.iter().position(|t| t == "BeginCommit").unwrap();
    assert_eq!(
        seen.last().unwrap(),
        "EndCommit",
        "nothing after EndCommit: {seen:?}"
    );
    assert!(
        seen[..begin]
            .iter()
            .all(|t| !matches!(t.as_str(), "CreateItems" | "UpdateItems" | "DeleteItems")),
        "{seen:?}"
    );
    let st = fake.state.lock().unwrap();
    assert!(!st.write_outside_commit);
    let (_, end) = st
        .requests
        .iter()
        .rev()
        .find(|(t, _)| t.ends_with("EndCommit"))
        .unwrap();
    let f = lohuwika_mcp::proto::fields(end).unwrap();
    assert_eq!(
        lohuwika_mcp::proto::get_uint(&f, 2).unwrap(),
        board::CMA_COMMIT
    );
    assert_eq!(
        lohuwika_mcp::proto::get_string(&f, 3).unwrap(),
        "lohuwika-mcp: pcb_add_via"
    );
    drop(st);
    s.finish();
}

#[test]
fn c5_move_reports_before_and_after() {
    let (_d, fake, c) = setup("pcb-c5");
    let mut s = edit_session(c, &fake);
    let a = s.call("pcb_move_item", json!({"uuid": R1, "x_mm": 52, "y_mm": 50}));
    let r = result(&a);
    assert_eq!(r["commit_id"], commit_id(1));
    assert_eq!(
        r["changed"],
        json!([{"uuid": R1, "type": "footprint",
                "before": {"x_mm": 50.0, "y_mm": 50.0, "rotation": 0.0},
                "after": {"x_mm": 52.0, "y_mm": 50.0, "rotation": 0.0}}])
    );
    assert_eq!(r["created"], json!([]));
    let fp = fake.item(R1).unwrap().1;
    let pad = children(&fp)
        .into_iter()
        .find(|(t, _)| t == board::types::PAD)
        .unwrap();
    assert_eq!(
        xy(&sub(&pad.1, &[7])),
        (mm(51.175), mm(50.0)),
        "pad moved along"
    );
    assert_eq!(xy(&sub(&m(&fp), &[7, 3, 2, 2])), (mm(52.0), mm(48.57)));
    // Turn by 90 deg around the new origin.
    let a = s.call(
        "pcb_move_item",
        json!({"uuid": R1, "x_mm": 52, "y_mm": 50, "rotation": 90}),
    );
    assert_eq!(result(&a)["changed"][0]["after"]["rotation"], 90.0);
    let fp = fake.item(R1).unwrap().1;
    let pad = children(&fp)
        .into_iter()
        .find(|(t, _)| t == board::types::PAD)
        .unwrap();
    assert_eq!(xy(&sub(&pad.1, &[7])), (mm(52.0), mm(50.825)));
    assert_eq!(sub(&pad.1, &[6, 6]).double(1), 90.0);
    s.finish();
}

#[test]
fn c5_move_track_and_via() {
    let (_d, fake, c) = setup("pcb-c5t");
    let mut s = edit_session(c, &fake);
    let a = s.call(
        "pcb_move_item",
        json!({"uuid": TRACK_GND, "x_mm": 41, "y_mm": 42}),
    );
    assert_eq!(
        result(&a)["changed"][0]["after"],
        json!({"x_mm": 41.0, "y_mm": 42.0, "end_x_mm": 46.0, "end_y_mm": 42.0})
    );
    let a = s.call(
        "pcb_move_item",
        json!({"uuid": VIA_VCC, "x_mm": 1, "y_mm": 2}),
    );
    assert_eq!(
        result(&a)["changed"][0]["after"],
        json!({"x_mm": 1.0, "y_mm": 2.0})
    );
    let a = s.call(
        "pcb_move_item",
        json!({"uuid": VIA_VCC, "x_mm": 1, "y_mm": 2, "rotation": 45}),
    );
    assert_eq!(
        error(&a),
        (
            -32011,
            format!("rotation applies only to footprints; item {VIA_VCC} is a via")
        )
    );
    s.finish();
}

#[test]
fn c6_failed_call_has_no_commit_id() {
    let (_d, fake, c) = setup("pcb-c6");
    let mut s = edit_session(c, &fake);
    fake.state.lock().unwrap().reject_create = Some((3, "bad item".into()));
    let a = s.call(
        "pcb_add_via",
        json!({"net": "VCC", "x_mm": 30, "y_mm": 30, "diameter_mm": 0.6, "drill_mm": 0.3}),
    );
    assert_eq!(error(&a), (-32006, "bad item".into()));
    assert!(a.get("result").is_none());
    assert!(!a.to_string().contains("commit_id"), "{a}");
    s.finish();
}

fn state_dir(d: &Path) -> PathBuf {
    d.join("state")
}

fn confirm_session(c: Command, fake: &FakeBoard, d: &Path) -> Mcp {
    let st = state_dir(d).to_string_lossy().into_owned();
    let s = Mcp::start(c, &["--allow", "read,edit", "--state-dir", &st]);
    assert_eq!(s.err_value("lohuwika-mcp: confirm edits: "), "on");
    s.err_value("lohuwika-mcp: LoHuWiKa: ");
    fake.clear();
    s
}

fn owner_cli(d: &Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_lohuwika-mcp"))
        .args(args)
        .arg("--state-dir")
        .arg(state_dir(d))
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

const VIA: &str = r#"{"net": "VCC", "x_mm": 30, "y_mm": 30, "diameter_mm": 0.6, "drill_mm": 0.3}"#;

#[test]
fn c7_confirmed_edit_is_applied() {
    let (d, fake, c) = setup("pcb-c7");
    let mut s = confirm_session(c, &fake, &d);
    let id = s.send("pcb_add_via", serde_json::from_str(VIA).unwrap());
    assert_eq!(
        s.err_value("lohuwika-mcp: call 1 waits for confirmation: "),
        "tool pcb_add_via; run: lohuwika-mcp confirm 1"
    );
    assert!(s.recv(Duration::from_millis(300)).is_none(), "waits");
    assert_eq!(
        fake.writes(),
        Vec::<String>::new(),
        "nothing written before confirm"
    );
    let (code, out, _) = owner_cli(&d, &["pending"]);
    assert_eq!(code, 0);
    let p: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(p["calls"][0]["call"], 1);
    assert_eq!(p["calls"][0]["tool"], "pcb_add_via");
    assert_eq!(p["calls"][0]["arguments"]["net"], "VCC");
    let (code, out, err) = owner_cli(&d, &["confirm", "1"]);
    assert_eq!((code, out.as_str()), (0, "call 1 confirmed\n"), "{err}");
    let a = s.recv(common::WAIT).unwrap();
    assert_eq!(a["id"], id);
    let uuid = result(&a)["created"][0].as_str().unwrap().to_owned();
    assert!(fake.item(&uuid).is_some());
    assert_eq!(fake.writes(), ["BeginCommit", "CreateItems", "EndCommit"]);
    s.finish();
}

#[test]
fn c9_ai_token_cannot_confirm() {
    let (d, fake, c) = setup("pcb-c9");
    let mut s = confirm_session(c, &fake, &d);
    let addr: std::net::SocketAddr = s
        .err_value("lohuwika-mcp: control channel: ")
        .parse()
        .unwrap();
    let session = std::fs::read_to_string(state_dir(&d).join("session-token")).unwrap();
    s.send("pcb_add_via", serde_json::from_str(VIA).unwrap());
    s.err_value("lohuwika-mcp: call 1 waits for confirmation: ");
    for t in [session.trim(), ""] {
        let a = lohuwika_mcp::control::request(addr, t, "confirm", &json!({"call": 1})).unwrap();
        assert_eq!(a, json!({"ok": false, "error": "wrong token"}));
    }
    assert!(
        s.recv(Duration::from_millis(300)).is_none(),
        "still waiting"
    );
    let (_, out, _) = owner_cli(&d, &["pending"]);
    assert_eq!(
        serde_json::from_str::<Value>(out.trim()).unwrap()["calls"][0]["call"],
        1
    );
    assert_eq!(fake.writes(), Vec::<String>::new());
    let (code, _, _) = owner_cli(&d, &["confirm", "1"]);
    assert_eq!(code, 0);
    result(&s.recv(common::WAIT).unwrap());
    s.finish();
}

#[test]
fn confirm_command_errors() {
    let (d, fake, c) = setup("pcb-cfe");
    let s = confirm_session(c, &fake, &d);
    let (code, out, err) = owner_cli(&d, &["confirm", "99"]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert_eq!(err, "lohuwika-mcp: error: no pending call 99\n");
    let (code, _, err) = owner_cli(&d, &["confirm", "x"]);
    assert_eq!(code, 2);
    assert_eq!(err, "lohuwika-mcp: error: call id must be a number: 'x'\n");
    s.finish();
    let o = Command::new(env!("CARGO_BIN_EXE_lohuwika-mcp"))
        .args(["confirm", "1"])
        .env("XDG_RUNTIME_DIR", d.join("empty-run"))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        "lohuwika-mcp: error: no running lohuwika-mcp found: use --state-dir <dir>\n"
    );
}

/// LoHuWiKa#352: `confirm` without `--state-dir` finds the one server that answers next to
/// folders that a crash left behind; two servers stay an error.
#[test]
fn confirm_ignores_stale_state_folders() {
    let (d, fake, c) = setup("pcb-352");
    let owner = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_lohuwika-mcp"))
            .args(args)
            .env("XDG_RUNTIME_DIR", d.join("run"))
            .output()
            .unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (
            o.status.code().unwrap_or(-1),
            text(&o.stdout),
            text(&o.stderr),
        )
    };
    let folders = d.join("run/lohuwika-mcp");
    let stale = |name: &str, addr: &str| {
        std::fs::create_dir_all(folders.join(name)).unwrap();
        std::fs::write(folders.join(name).join("control-addr"), addr).unwrap();
        std::fs::write(folders.join(name).join("owner-token"), "old").unwrap();
    };
    stale("1", "127.0.0.1:1");
    let none = "lohuwika-mcp: error: no running lohuwika-mcp found: use --state-dir <dir>\n";
    assert_eq!(owner(&["pending"]), (1, String::new(), none.to_owned()));

    let mut s = Mcp::start(c, &["--allow", "read,edit"]);
    let addr = s.err_value("lohuwika-mcp: control channel: ");
    s.err_value("lohuwika-mcp: LoHuWiKa: ");
    fake.clear();
    // The port of a stale folder can belong to another server now: its token is wrong there.
    stale("2", &addr);
    stale("3", "no address");
    s.send("pcb_add_via", serde_json::from_str(VIA).unwrap());
    s.err_value("lohuwika-mcp: call 1 waits for confirmation: ");
    let (code, out, err) = owner(&["confirm", "1"]);
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (0, "call 1 confirmed\n", "")
    );
    result(&s.recv(common::WAIT).unwrap());

    let mut c = common::mcp_command(&d);
    c.env("KICAD_API_SOCKET", &fake.path);
    let other = Mcp::start(c, &["--allow", "read,edit"]);
    other.err_value("lohuwika-mcp: LoHuWiKa: ");
    let (code, out, err) = owner(&["confirm", "1"]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(
        err.starts_with("lohuwika-mcp: error: more than one lohuwika-mcp runs (")
            && err.ends_with("): use --state-dir <dir>\n")
            && err.matches(", ").count() == 1,
        "{err}"
    );
    other.finish();
    s.finish();
}

#[test]
fn c10_kicad_rejects_and_the_commit_is_dropped() {
    let (_d, fake, c) = setup("pcb-c10");
    let mut s = edit_session(c, &fake);
    let before = fake.items();
    let text = "attempted to add item with no overlapping layers with the board";
    fake.state.lock().unwrap().reject_create = Some((3, text.into()));
    let a = s.call(
        "pcb_add_track",
        json!({"net": "GND", "layer": "F.Cu", "width_mm": 0.2, "points": [[1, 1], [2, 2]]}),
    );
    assert_eq!(error(&a), (-32006, text.into()));
    assert_eq!(a["error"]["data"]["error"], "kicad_error");
    assert_eq!(fake.writes(), ["BeginCommit", "CreateItems", "EndCommit"]);
    let st = fake.state.lock().unwrap();
    let (_, end) = st
        .requests
        .iter()
        .rev()
        .find(|(t, _)| t.ends_with("EndCommit"))
        .unwrap();
    let f = lohuwika_mcp::proto::fields(end).unwrap();
    assert_eq!(
        lohuwika_mcp::proto::get_uint(&f, 2).unwrap(),
        board::CMA_DROP
    );
    assert!(st.commits.is_empty());
    drop(st);
    assert_eq!(fake.items(), before);
    s.finish();
}

/// LoHuWiKa#356: a commit without an id is dropped, nothing is written.
#[test]
fn begin_commit_without_an_id() {
    let (_d, fake, c) = setup("pcb-noid");
    let mut s = edit_session(c, &fake);
    let before = fake.items();
    fake.state.lock().unwrap().no_commit_id = true;
    let a = s.call("pcb_delete_items", json!({"uuids": [TRACK_GND]}));
    assert_eq!(
        error(&a),
        (
            -32006,
            "unexpected answer from KiCad: BeginCommit gave no commit id".into()
        )
    );
    assert_eq!(fake.writes(), ["BeginCommit", "EndCommit"]);
    assert_eq!(fake.items(), before);
    // The next call works again.
    fake.state.lock().unwrap().no_commit_id = false;
    result(&s.call("pcb_delete_items", json!({"uuids": [TRACK_GND]})));
    assert!(fake.item(TRACK_GND).is_none());
    s.finish();
}

/// LoHuWiKa#356: KiCad refuses to delete an item; the whole commit is dropped.
#[test]
fn an_immutable_item_is_not_deleted() {
    let (_d, fake, c) = setup("pcb-immutable");
    let mut s = edit_session(c, &fake);
    let before = fake.items();
    fake.state.lock().unwrap().immutable = true;
    let a = s.call("pcb_delete_items", json!({"uuids": [TRACK_GND, VIA_VCC]}));
    assert_eq!(error(&a), (-32006, "KiCad answered IDS_IMMUTABLE".into()));
    assert_eq!(fake.writes(), ["BeginCommit", "DeleteItems", "EndCommit"]);
    assert_eq!(fake.items(), before);
    assert!(fake.state.lock().unwrap().commits.is_empty());
    s.finish();
}

/// LoHuWiKa#356: an item type this server does not know is refused before any write.
#[test]
fn an_unknown_item_type_is_not_deleted() {
    const BARCODE: &str = "66666666-6666-4666-8666-666666666666";
    let (_d, fake, c) = setup("pcb-barcode");
    let mut id = lohuwika_mcp::proto::Writer::new();
    id.message(1, &board::kiid(BARCODE));
    let item = ("kiapi.board.types.Barcode".to_owned(), id.into_bytes());
    fake.state.lock().unwrap().items.push(item);
    let mut s = edit_session(c, &fake);
    let before = fake.items();
    let a = s.call("pcb_delete_items", json!({"uuids": [TRACK_GND, BARCODE]}));
    assert_eq!(
        error(&a),
        (-32011, "pcb_delete_items cannot delete a Barcode".into())
    );
    assert!(fake.writes().is_empty());
    assert_eq!(fake.items(), before);
    s.finish();
}

/// LoHuWiKa#356: a library of another program in the project's `fp-lib-table`.
#[test]
fn a_library_of_another_type_is_refused() {
    let (d, fake, c) = setup("pcb-libtype");
    let table = d.join("prj/fp-lib-table");
    let kicad = std::fs::read_to_string(&table).unwrap();
    std::fs::write(&table, kicad.replace("\"KiCad\"", "\"Eagle\"")).unwrap();
    let mut s = edit_session(c, &fake);
    let args = json!({"lib_id": LIB, "ref": "R9", "x_mm": 1, "y_mm": 1});
    let a = s.call("pcb_place_footprint", args.clone());
    assert_eq!(
        error(&a),
        (
            -32011,
            format!(
                "footprint '{LIB}' not found: library 'Resistor_SMD' has type Eagle; \
                 only KiCad libraries are supported"
            )
        )
    );
    assert!(fake.writes().is_empty());
    std::fs::write(&table, kicad).unwrap();
    result(&s.call("pcb_place_footprint", args));
    assert_eq!(find_ref(&fake, "R9").len(), 1);
    s.finish();
}

#[test]
fn c11_kicad_closes_before_end_commit() {
    let (_d, fake, c) = setup("pcb-c11");
    let mut s = edit_session(c, &fake);
    fake.state.lock().unwrap().die_on = Some("EndCommit".into());
    let a = s.call(
        "pcb_add_via",
        json!({"net": "VCC", "x_mm": 30, "y_mm": 30, "diameter_mm": 0.6, "drill_mm": 0.3}),
    );
    assert_eq!(
        error(&a),
        (-32004, "KiCad closed during the request".into())
    );
    // The server goes on.
    let a = s.call("pcb_add_via", serde_json::from_str(VIA).unwrap());
    assert_eq!(
        error(&a),
        (-32002, "KiCad is not running or its API is disabled".into())
    );
    s.finish();
}

#[test]
fn c12_edit_an_unlocked_footprint() {
    let (_d, fake, c) = setup("pcb-c12");
    let mut s = edit_session(c, &fake);
    let a = s.call(
        "pcb_set_field",
        json!({"uuid": R1, "name": "Value", "value": "4k7"}),
    );
    assert_eq!(
        result(&a)["changed"],
        json!([{"uuid": R1, "type": "footprint",
                "before": {"name": "Value", "value": "10k"},
                "after": {"name": "Value", "value": "4k7"}}])
    );
    assert_eq!(
        board::field_value(&sub(&m(&fake.item(R1).unwrap().1), &[8])).as_deref(),
        Some("4k7")
    );
    // A new user field is added hidden.
    let a = s.call(
        "pcb_set_field",
        json!({"uuid": R1, "name": "MPN", "value": "X1"}),
    );
    assert_eq!(
        result(&a)["changed"][0]["before"],
        json!({"name": "MPN", "value": null})
    );
    let f = children(&fake.item(R1).unwrap().1)
        .into_iter()
        .find(|(t, f)| t == board::types::FIELD && f.string(2) == "MPN")
        .unwrap();
    assert_eq!(board::field_value(&f.1).as_deref(), Some("X1"));
    assert_eq!(f.1.uint(4), 0, "hidden");
    // Reference change to a used one.
    let a = s.call(
        "pcb_set_field",
        json!({"uuid": R1, "name": "Reference", "value": "R2"}),
    );
    assert_eq!(error(&a), (-32011, "reference 'R2' already exists".into()));
    let a = s.call(
        "pcb_set_field",
        json!({"uuid": R1, "name": "", "value": "x"}),
    );
    assert_eq!(
        error(&a),
        (-32602, "argument 'name' must not be empty".into())
    );
    let a = s.call(
        "pcb_set_field",
        json!({"uuid": R1, "name": "Reference", "value": ""}),
    );
    assert_eq!(
        error(&a),
        (
            -32602,
            "argument 'value' must not be empty for the field Reference".into()
        )
    );
    let a = s.call(
        "pcb_set_field",
        json!({"uuid": R1, "name": "Reference", "value": "R7"}),
    );
    assert_eq!(result(&a)["changed"][0]["after"]["value"], "R7");
    let a = s.call(
        "pcb_set_field",
        json!({"uuid": TRACK_GND, "name": "Value", "value": "x"}),
    );
    assert_eq!(
        error(&a),
        (
            -32011,
            format!("item {TRACK_GND} is a track; pcb_set_field changes fields of footprints")
        )
    );
    s.finish();
}

#[test]
fn c13_locked_items_are_refused_before_any_write() {
    let (_d, fake, c) = setup("pcb-c13");
    let mut s = edit_session(c, &fake);
    let before = fake.items();
    for (tool, args, uuid) in [
        (
            "pcb_move_item",
            json!({"uuid": R2_LOCKED, "x_mm": 1, "y_mm": 1}),
            R2_LOCKED,
        ),
        (
            "pcb_set_field",
            json!({"uuid": R2_LOCKED, "name": "Value", "value": "1"}),
            R2_LOCKED,
        ),
        (
            "pcb_delete_items",
            json!({"uuids": [TRACK_GND, TRACK_LOCKED]}),
            TRACK_LOCKED,
        ),
    ] {
        let a = s.call(tool, args);
        assert_eq!(
            error(&a),
            (-32011, format!("item {uuid} is locked")),
            "{tool}"
        );
    }
    assert_eq!(fake.writes(), Vec::<String>::new());
    assert!(
        fake.seen().contains(&"GetItemsById".to_owned()),
        "lock state read"
    );
    assert_eq!(fake.items(), before);
    s.finish();
}

#[test]
fn c14_read_session_cannot_edit() {
    let (_d, fake, c) = setup("pcb-c14");
    let mut s = Mcp::start(c, &["--allow", "read"]);
    s.err_value("lohuwika-mcp: LoHuWiKa: ");
    fake.clear();
    let a = s.call("pcb_add_via", serde_json::from_str(VIA).unwrap());
    assert_eq!(
        error(&a),
        (
            -32001,
            "permission denied: tool pcb_add_via needs level edit, session has read".into()
        )
    );
    assert_eq!(fake.seen(), Vec::<String>::new(), "KiCad gets nothing");
    s.finish();
}

#[test]
fn c17_edit_session_creates_the_via() {
    let (_d, fake, c) = setup("pcb-c17");
    let mut s = edit_session(c, &fake);
    let a = s.call("pcb_add_via", serde_json::from_str(VIA).unwrap());
    let uuid = result(&a)["created"][0].as_str().unwrap().to_owned();
    let v = m(&fake.item(&uuid).unwrap().1);
    assert_eq!(xy(&sub(&v, &[2])), (mm(30.0), mm(30.0)));
    assert_eq!(xy(&sub(&v, &[3, 3, 3])), (300_000, 300_000), "drill");
    assert_eq!(sub(&v, &[5]).string(2), "VCC");
    s.finish();
}

#[test]
fn c15_unknown_net() {
    let (_d, fake, c) = setup("pcb-c15");
    let mut s = edit_session(c, &fake);
    let before = fake.items();
    let a = s.call(
        "pcb_add_track",
        json!({"net": "NOPE", "layer": "F.Cu", "width_mm": 0.2, "points": [[1, 1], [2, 2]]}),
    );
    assert_eq!(error(&a), (-32011, "net 'NOPE' not found".into()));
    let a = s.call(
        "pcb_add_via",
        json!({"net": "NOPE", "x_mm": 1, "y_mm": 1, "diameter_mm": 0.6, "drill_mm": 0.3}),
    );
    assert_eq!(error(&a), (-32011, "net 'NOPE' not found".into()));
    assert_eq!(fake.writes(), Vec::<String>::new());
    assert_eq!(fake.items(), before);
    s.finish();
}

#[test]
fn c16_duplicate_reference() {
    let (_d, fake, c) = setup("pcb-c16");
    let mut s = edit_session(c, &fake);
    let args = json!({"lib_id": LIB, "ref": "R99", "x_mm": 50, "y_mm": 50});
    result(&s.call("pcb_place_footprint", args.clone()));
    fake.clear();
    let a = s.call("pcb_place_footprint", args);
    assert_eq!(error(&a), (-32011, "reference 'R99' already exists".into()));
    assert_eq!(fake.writes(), Vec::<String>::new());
    assert_eq!(find_ref(&fake, "R99").len(), 1);
    s.finish();
}

#[test]
fn delete_items_and_undo() {
    let (_d, fake, c) = setup("pcb-del");
    let mut s = edit_session(c, &fake);
    let before = fake.items();
    let a = s.call(
        "pcb_delete_items",
        json!({"uuids": [TRACK_GND, VIA_VCC, TRACK_GND]}),
    );
    let r = result(&a);
    assert_eq!(r["deleted"], json!([TRACK_GND, VIA_VCC]));
    assert!(fake.item(TRACK_GND).is_none() && fake.item(VIA_VCC).is_none());
    fake.undo();
    assert_eq!(fake.items(), before);
    let a = s.call("pcb_delete_items", json!({"uuids": [TRACK_GND, "nope"]}));
    assert_eq!(
        error(&a),
        (
            -32011,
            "the requested item ID is not present in the given document".into()
        )
    );
    let a = s.call("pcb_delete_items", json!({"uuids": []}));
    assert_eq!(
        error(&a),
        (-32602, "argument 'uuids' must not be empty".into())
    );
    let pad = format!("{R1}-p1");
    let a = s.call("pcb_delete_items", json!({"uuids": [&pad]}));
    assert_eq!(
        error(&a),
        (
            -32011,
            format!("item {pad} is a pad of a footprint; edit or delete the footprint")
        )
    );
    let a = s.call("pcb_move_item", json!({"uuid": &pad, "x_mm": 1, "y_mm": 1}));
    assert_eq!(
        error(&a),
        (
            -32011,
            "pcb_move_item cannot move a pad; it moves footprints, tracks, arcs and vias".into()
        )
    );
    assert_eq!(fake.items(), before);
    s.finish();
}

#[test]
fn bad_track_and_via_arguments() {
    let (_d, fake, c) = setup("pcb-args");
    let mut s = edit_session(c, &fake);
    for (tool, args, msg) in [
        (
            "pcb_add_track",
            json!({"net": "GND", "layer": "F.Cu", "width_mm": 0.2, "points": [[1, 1]]}),
            "argument 'points' needs at least 2 points",
        ),
        (
            "pcb_add_track",
            json!({"net": "GND", "layer": "F.Cu", "width_mm": 0.2, "points": [[1, 1], [1, 1]]}),
            "argument 'points' has two equal points in a row",
        ),
        (
            "pcb_add_track",
            json!({"net": "GND", "layer": "F.SilkS", "width_mm": 0.2, "points": [[1, 1], [2, 1]]}),
            "argument 'layer' must be a copper layer (F.Cu, In1.Cu to In30.Cu, B.Cu)",
        ),
        (
            "pcb_add_track",
            json!({"net": "GND", "layer": "F.Cu", "width_mm": 0, "points": [[1, 1], [2, 1]]}),
            "argument 'width_mm' must be greater than 0 and at most 2000 mm",
        ),
        (
            "pcb_add_track",
            json!({"net": "GND", "layer": "F.Cu", "width_mm": 0.2, "points": [[1, "a"]]}),
            "argument 'points' must be a list of [x, y] points",
        ),
        (
            "pcb_add_via",
            json!({"net": "GND", "x_mm": 1, "y_mm": 1, "diameter_mm": 0.3, "drill_mm": 0.3}),
            "argument 'drill_mm' must be smaller than 'diameter_mm'",
        ),
    ] {
        assert_eq!(error(&s.call(tool, args)), (-32602, msg.into()), "{msg}");
    }
    assert_eq!(fake.writes(), Vec::<String>::new());
    s.finish();
}

#[test]
fn no_board_open_and_busy_kicad() {
    let (_d, fake, c) = setup("pcb-nob");
    let mut s = edit_session(c, &fake);
    let doc = fake.state.lock().unwrap().doc.take();
    let a = s.call("pcb_add_via", serde_json::from_str(VIA).unwrap());
    assert_eq!(error(&a), (-32008, "no open document".into()));
    assert_eq!(a["error"]["data"]["error"], "no_document");
    fake.state.lock().unwrap().doc = doc;
    fake.state.lock().unwrap().busy = true;
    fake.clear();
    let a = s.call("pcb_add_via", serde_json::from_str(VIA).unwrap());
    assert_eq!(
        error(&a),
        (
            -32006,
            "KiCad is busy and cannot respond to API requests right now".into()
        )
    );
    let n = fake
        .seen()
        .iter()
        .filter(|t| *t == "GetOpenDocuments")
        .count();
    assert_eq!(n, 1, "no retry");
    assert_eq!(fake.writes(), Vec::<String>::new());
    s.finish();
}

#[test]
fn board_closed_after_open_gives_the_kicad_text() {
    let (_d, fake, c) = setup("pcb-closed");
    let mut s = edit_session(c, &fake);
    let before = fake.items();
    fake.state.lock().unwrap().closed_after_open = true;
    let a = s.call("pcb_move_item", json!({"uuid": R1, "x_mm": 1, "y_mm": 1}));
    assert_eq!(
        error(&a),
        (
            -32006,
            "the requested document demo.kicad_pcb is not open".into()
        )
    );
    assert_eq!(fake.writes(), Vec::<String>::new());
    assert_eq!(fake.items(), before);
    s.finish();
}

#[test]
fn tools_are_listed_with_level_edit() {
    let (_d, fake, c) = setup("pcb-list");
    let mut s = edit_session(c, &fake);
    let a = s.call("get_status", json!({}));
    assert_eq!(result(&a)["permissions"], json!(["read", "edit"]));
    drop(s);
    let (_d, _fake, c) = setup("pcb-list2");
    let mut st = common::Stdio1::start(c, &["--allow", "edit"]);
    let a = st.request("tools/list", json!({}));
    let tools = a["result"]["tools"].as_array().unwrap();
    let edit: Vec<&str> = tools
        .iter()
        .filter(|t| {
            t["description"]
                .as_str()
                .unwrap()
                .ends_with("Permission level: edit.")
        })
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    // layout_config_set of LoHuWiKa#042 is the first tool of level edit.
    // TC-114-2: create_part of LoHuWiKa#114 is the last one.
    assert_eq!(
        edit,
        [
            "layout_config_set",
            "pcb_place_footprint",
            "pcb_move_item",
            "pcb_add_track",
            "pcb_add_via",
            "pcb_delete_items",
            "pcb_set_field",
            "create_part"
        ]
    );
    for t in tools
        .iter()
        .filter(|t| edit.contains(&t["name"].as_str().unwrap()))
    {
        assert_eq!(t["annotations"]["readOnlyHint"], false);
    }
    st.finish();
}

mod speed_slow {
    use super::*;

    /// C8: 60 s without confirmation (about 61 s).
    #[test]
    fn c8_unconfirmed_edit_fails_after_60_s() {
        let (d, fake, c) = setup("pcb-c8");
        let mut s = confirm_session(c, &fake, &d);
        let before = fake.items();
        let t0 = Instant::now();
        let id = s.send("pcb_add_via", serde_json::from_str(VIA).unwrap());
        let a = s.recv(Duration::from_secs(90)).expect("answer within 90 s");
        let took = t0.elapsed();
        assert_eq!(a["id"], id);
        assert_eq!(error(&a), (-32012, "edit not confirmed within 60 s".into()));
        assert_eq!(a["error"]["data"]["error"], "edit_not_confirmed");
        assert!(took >= Duration::from_secs(60), "{took:?}");
        assert_eq!(fake.writes(), Vec::<String>::new());
        assert_eq!(fake.items(), before, "board unchanged");
        let (code, out, _) = owner_cli(&d, &["pending"]);
        assert_eq!((code, out.trim()), (0, r#"{"calls":[]}"#));
        let err = s.finish();
        assert!(
            err.contains(&"lohuwika-mcp: call 1: not confirmed within 60 s".to_owned()),
            "{err:?}"
        );
    }
}

/// LoHuWiKa#334, seen with a real KiCad: the polygon of a turned rectangle was moved and turned twice.
#[test]
fn t334_a_turned_rectangle_stays_on_its_footprint() {
    use lohuwika_mcp::footprint::{from_kicad_mod, transform, Xf};
    let text = r#"(footprint "T" (layer "F.Cu")
        (fp_rect (start -0.8 -0.4) (end 0.8 0.4) (stroke (width 0.1) (type solid)) (fill no) (layer "F.Fab")))"#;
    let mut fp = from_kicad_mod(text, "Lib", "T").unwrap().item;
    let place = |from, to, deg| Xf {
        from,
        to,
        deg,
        mirror: false,
    };
    // As the edit in KiCad: placed, then moved by 2 mm and turned by 45 degrees.
    transform(&mut fp, &place((0, 0), (mm(50.0), mm(50.0)), 0.0)).unwrap();
    let to = (mm(52.0), mm(50.0));
    transform(&mut fp, &place((mm(50.0), mm(50.0)), to, 45.0)).unwrap();
    let all = children(&fp.msg.encode());
    let shape = all.iter().find(|c| c.0 == board::types::SHAPE);
    let shape = &shape.expect("shape").1;
    assert!(!sub(shape, &[1]).has(5), "a rectangle again");
    let nodes = sub(shape, &[1, 8, 1, 1]).msgs(1).unwrap();
    let corners: Vec<(i64, i64)> = nodes.iter().map(|n| xy(&sub(n, &[1]))).collect();
    // KiCad turns counter-clockwise with y down: (x, y) to (x + y, y - x) / sqrt(2).
    let turned = |x: f64, y: f64| {
        let half = 0.5f64.sqrt();
        (to.0 + mm((x + y) * half), to.1 + mm((y - x) * half))
    };
    let want = [(-0.8, -0.4), (0.8, -0.4), (0.8, 0.4), (-0.8, 0.4)].map(|(x, y)| turned(x, y));
    for (got, want) in corners.iter().zip(want) {
        assert!(
            (got.0 - want.0).abs() <= 1 && (got.1 - want.1).abs() <= 1,
            "{corners:?} for {want:?}"
        );
    }
    assert_eq!(corners.len(), 4);
}
