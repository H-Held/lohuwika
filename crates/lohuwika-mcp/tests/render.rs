// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Images of the design (LoHuWiKa#023, eval C1 to C18): a stand-in for KiCad over IPC, and a
//! stand-in for `kicad-cli`. The tests `real_...` use the real `kicad-cli` of KiCad 10:
//! `KICAD_CLI=<path> cargo test -p lohuwika-mcp --test render -- --ignored`. Unix only: Unix
//! socket and shell script; the drawing itself is tested in `src/render.rs` on every system.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

mod common;

use common::nng::{self, inner, reply, Answer};
use common::script::script;
use common::{error, fixture, temp_dir};
use lohuwika_mcp::checks::CheckConfig;
use lohuwika_mcp::kicad::{self, KicadClient};
use lohuwika_mcp::proto::{self, Writer};
use lohuwika_mcp::render;
use lohuwika_mcp::server::{Config, Server};
use lohuwika_mcp::tools::Levels;
use resvg::tiny_skia::Pixmap;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Board with the outline (10, 20) to (60, 50): a pad of 4 x 2 mm at (20, 30) on F.Cu, and one of
/// 2 x 2 mm at (50, 40) on B.Cu. `NAME` is the net name.
const BOARD: &str = r#"(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0")
  (general (thickness 1.6)) (paper "A4")
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
  (footprint "t:A" (layer "F.Cu") (uuid "00000023-0000-4000-8000-000000000001") (at 20 30)
    (property "Reference" "A1" (at 0 -4 0) (layer "F.SilkS") (hide yes) (uuid "00000023-0000-4000-8000-000000000002") (effects (font (size 1 1) (thickness 0.15))))
    (pad "1" smd rect (at 0 0) (size 4 2) (layers "F.Cu") (net "NAME") (uuid "00000023-0000-4000-8000-000000000003")))
  (footprint "t:B" (layer "B.Cu") (uuid "00000023-0000-4000-8000-000000000004") (at 50 40)
    (property "Reference" "B1" (at 0 -4 0) (layer "F.SilkS") (hide yes) (uuid "00000023-0000-4000-8000-000000000005") (effects (font (size 1 1) (thickness 0.15))))
    (pad "1" smd rect (at 0 0) (size 2 2) (layers "B.Cu") (net "NAME") (uuid "00000023-0000-4000-8000-000000000006")))
  (gr_rect (start 10 20) (end 60 50) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "00000023-0000-4000-8000-000000000007"))
)
"#;

/// Stand-in: like KiCad 10.0.8 it writes a `.kicad_prl` next to a file with a project, refuses a
/// cut root file, and does not care about a cut sheet below. The pictures come from `pictures`.
fn stand_in(dir: &Path) -> OsString {
    let body = r#"
pictures='DIR/pictures'
[ "$1" = version ] && { echo 10.0.8; exit 0; }
echo "$@" >> 'DIR/calls'
out=""; prev=""; in=""
for a in "$@"; do [ "$prev" = "--output" ] && out="$a"; prev="$a"; in="$a"; done
[ -f "${in%.*}.kicad_pro" ] && echo written > "${in%.*}.kicad_prl"
case "$1 $2" in
"sch export")
  [ "$(tail -c 2 "$in")" = ")" ] || { echo 'Failed to load schematic' >&2; exit 3; }
  mkdir -p "$out"; cp "$pictures"/sheets/* "$out"/;;
"pcb export")
  if grep -q '"LIVE"' "$in"; then cp "$pictures/live.svg" "$out"; else cp "$pictures/board.svg" "$out"; fi;;
"pcb render")
  case "$*" in *--rotate=*) echo "Unknown argument" >&2; exit 1;; esac
  cp "$pictures/3d.png" "$out";;
esac
exit 0"#;
    let body = body.replace("DIR", dir.to_str().unwrap());
    script(&dir.join("kicad-cli"), &body).into_os_string()
}

fn svg(shape: &str) -> String {
    format!(
        "<?xml version=\"1.0\" standalone=\"no\"?>\n<svg\n  xmlns=\"http://www.w3.org/2000/svg\"\n  \
         width=\"297.0022mm\" height=\"210.0072mm\" viewBox=\"0.0000 0.0000 297.0022 210.0072\">\n\
         {shape}\n</svg>\n"
    )
}

fn pictures(dir: &Path) {
    let p = dir.join("pictures");
    std::fs::create_dir_all(p.join("sheets")).unwrap();
    let pads = "<rect x=\"18\" y=\"29\" width=\"4\" height=\"2\" fill=\"#C83434\"/>";
    std::fs::write(p.join("board.svg"), svg(pads)).unwrap();
    std::fs::write(
        p.join("live.svg"),
        svg("<rect x=\"10\" y=\"20\" width=\"50\" height=\"30\"/>"),
    )
    .unwrap();
    for (name, x) in [("demo", 10), ("demo-ch1", 110), ("demo-ch2", 210)] {
        let shape = format!("<rect x=\"{x}\" y=\"10\" width=\"50\" height=\"50\"/>");
        std::fs::write(p.join(format!("sheets/{name}.svg")), svg(&shape)).unwrap();
    }
    let mut image = Pixmap::new(1280, 960).unwrap();
    image.fill(resvg::tiny_skia::Color::BLACK);
    std::fs::write(p.join("3d.png"), image.encode_png().unwrap()).unwrap();
}

struct Setup {
    dir: PathBuf,
    project: PathBuf,
    cli: OsString,
    open: bool,
    /// What KiCad saves as the copy of the live board.
    live: String,
}

/// Project `demo` with the board and the sheets `/`, `/ch1/` and `/ch2/` (one file).
fn setup(name: &str) -> Setup {
    let dir = temp_dir(&format!("render-{name}"));
    let project = dir.join("project");
    std::fs::create_dir(&project).unwrap();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lohuwika-cli/tests/data/kicad/hier");
    std::fs::copy(data.join("hier.kicad_sch"), project.join("demo.kicad_sch")).unwrap();
    std::fs::copy(data.join("amp.kicad_sch"), project.join("amp.kicad_sch")).unwrap();
    std::fs::write(project.join("demo.kicad_pro"), "{}\n").unwrap();
    std::fs::write(project.join("demo.kicad_pcb"), BOARD).unwrap();
    pictures(&dir);
    let cli = stand_in(&dir);
    Setup {
        project,
        cli,
        open: true,
        live: BOARD.to_owned(),
        dir,
    }
}

/// With the real `kicad-cli`.
fn real(name: &str) -> Setup {
    let mut s = setup(name);
    s.cli = std::env::var_os("KICAD_CLI").expect("KICAD_CLI");
    s
}

fn ok(ty: &str, w: Writer) -> Vec<u8> {
    reply(kicad::AS_OK, "", ty, &w.into_bytes())
}

impl Setup {
    fn call(&self, tool: &str, args: Value) -> Value {
        let (project, live, open) = (self.project.clone(), self.live.clone(), self.open);
        let fx = fixture();
        let sockets = self.dir.join("s");
        std::fs::create_dir_all(&sockets).unwrap();
        let socket = nng::serve(&sockets, move |req| {
            let (ty, value) = inner(req);
            let name = ty.rsplit('.').next().unwrap();
            let unhandled = || {
                reply(
                    kicad::AS_UNHANDLED,
                    "no handler",
                    "google.protobuf.Empty",
                    &[],
                )
            };
            Answer::Reply(match name {
                "Ping" => fx["ping_ok"].clone(),
                "GetVersion" => fx["version_10_0_8"].clone(),
                "GetLoHuWiKaEdaInfo" => fx["fork_info_unhandled"].clone(),
                "GetOpenDocuments" => {
                    let kind = proto::get_uint(&proto::fields(&value).unwrap(), 1).unwrap();
                    if kind != 3 || !open {
                        unhandled()
                    } else {
                        let (mut p, mut d, mut w) = (Writer::new(), Writer::new(), Writer::new());
                        p.string(1, "demo");
                        p.string(2, project.to_str().unwrap());
                        d.uint(1, 3);
                        d.string(4, "demo.kicad_pcb");
                        d.message(5, &p);
                        w.message(1, &d);
                        ok("kiapi.common.commands.GetOpenDocumentsResponse", w)
                    }
                }
                "SaveCopyOfDocument" => {
                    let path = proto::get_string(&proto::fields(&value).unwrap(), 2).unwrap();
                    std::fs::write(&path, &live).unwrap();
                    std::fs::write(Path::new(&path).with_extension("kicad_pro"), "{}\n").unwrap();
                    ok("google.protobuf.Empty", Writer::new())
                }
                _ => unhandled(),
            })
        });
        let mut cfg = Config::from_env();
        cfg.levels = Levels::parse("read").unwrap();
        cfg.kicad = KicadClient {
            socket: Some(socket),
            token: String::new(),
            client_name: "lohuwika-mcp-test".into(),
            timeout: kicad::CALL_TIMEOUT,
        };
        cfg.lohuwika_bin = None;
        cfg.path = None;
        let mut server = Server::new(cfg);
        for t in render::tools(&CheckConfig {
            kicad_cli: Some(self.cli.clone()),
            path: None,
            timeout: Duration::from_secs(60),
            temp_root: self.temp(),
            log: Arc::new(|_| {}),
        }) {
            server.add_tool(t);
        }
        let before = self.files();
        let a = server.handle_value(json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": tool, "arguments": args},
        }));
        // C4, C17, C18: after every call.
        assert_eq!(self.files(), before, "files of the user");
        assert_eq!(
            std::fs::read_dir(self.temp()).unwrap().count(),
            0,
            "temporary files"
        );
        a.unwrap()
    }

    fn temp(&self) -> PathBuf {
        let p = self.dir.join("tmp");
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let all = std::fs::read_dir(&self.project)
            .unwrap()
            .map(|e| e.unwrap().path());
        all.map(|p| (p.clone(), std::fs::read(p).unwrap()))
            .collect()
    }

    fn refused(&self, tool: &str, args: Value, code: i64, text: &str) {
        assert_eq!(error(&self.call(tool, args)), (code, text.to_owned()));
    }
}

fn from_base64(text: &str) -> Vec<u8> {
    let sign = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("{c}"),
    };
    let mut out = Vec::new();
    for four in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = four.iter().fold(0u32, |b, c| b << 6 | u32::from(sign(*c)));
        let bits = bits << (6 * (4 - four.len()));
        out.extend_from_slice(&bits.to_be_bytes()[1..four.len()]);
    }
    out
}

/// The answer without images, and the images.
fn images(a: &Value) -> (Value, Vec<Pixmap>) {
    assert!(a.get("error").is_none(), "{a}");
    let content = a["result"]["content"].as_array().unwrap();
    let v = a["result"]["structuredContent"].clone();
    let text = content[0]["text"].as_str().unwrap();
    assert_eq!(serde_json::from_str::<Value>(text).unwrap(), v);
    let all = content[1..].iter().map(|c| {
        assert_eq!(
            (&c["type"], &c["mimeType"]),
            (&json!("image"), &json!("image/png"))
        );
        let png = from_base64(c["data"].as_str().unwrap());
        assert!(!text.contains("$png"));
        Pixmap::decode_png(&png).unwrap()
    });
    (v, all.collect())
}

fn one(a: &Value) -> (Value, Pixmap) {
    let (v, mut all) = images(a);
    assert_eq!(all.len(), 1);
    let image = all.remove(0);
    assert_eq!(v["width_px"], image.width());
    assert_eq!(v["height_px"], image.height());
    assert_eq!(v["kicad_version"], "10.0.8");
    assert!(v["arguments"].as_array().unwrap().len() > 4);
    (v, image)
}

/// The pixel has a colour, that is, it is not white.
fn drawn(image: &Pixmap, x: u32, y: u32) -> bool {
    let c = image.pixel(x, y).unwrap();
    c.red() < 250 || c.green() < 250 || c.blue() < 250
}

/// C5: 10 x 10 mm from (15, 25), 40 pixels per mm. The pad goes from (18, 29) to (22, 31) mm, so
/// from (120, 160) to (280, 240) px. Nothing of the other pad at (50, 40).
fn check_area(s: &Setup) {
    let area = json!({"x_mm": 15, "y_mm": 25, "width_mm": 10, "height_mm": 10});
    let args = json!({"layers": ["F.Cu", "Edge.Cuts"], "area": area, "scale": 40});
    let (v, image) = one(&s.call("render_board_layers", args));
    assert_eq!((image.width(), image.height()), (400, 400));
    let want = json!({"x_mm": 15.0, "y_mm": 25.0, "width_mm": 10.0, "height_mm": 10.0});
    assert_eq!((&v["source"], &v["area"]), (&json!("live"), &want));
    assert_eq!(v["layers"], json!(["F.Cu", "Edge.Cuts"]));
    for (x, y, inside) in [
        (123, 200, true),
        (276, 200, true),
        (200, 163, true),
        (200, 236, true),
        (116, 200, false),
        (283, 200, false),
        (200, 156, false),
        (200, 243, false),
        (5, 5, false),
        (395, 395, false),
    ] {
        assert_eq!(drawn(&image, x, y), inside, "{x} {y}");
    }
}

#[test]
fn c5_only_the_area_is_shown() {
    check_area(&setup("c5"));
}

/// C15: the whole board (50 x 30 mm) with 1 mm around it.
#[test]
fn c15_the_whole_board_without_an_area() {
    let s = setup("c15");
    let (v, image) = one(&s.call("render_board_layers", json!({})));
    let want = json!({"x_mm": 9.0, "y_mm": 19.0, "width_mm": 52.0, "height_mm": 32.0});
    assert_eq!(v["area"], want);
    assert_eq!((image.width(), image.height()), (1024, 630));
    let (_, image) = one(&s.call("render_board_layers", json!({"scale": 1})));
    assert_eq!((image.width(), image.height()), (52, 32));
}

#[test]
fn c6_c7_c8_c16_wrong_areas_layers_and_sizes() {
    let s = setup("c6");
    let refused = |args: Value, text: &str| s.refused("render_board_layers", args, -32602, text);
    let area = |x: f64, y: f64, w: f64, h: f64| json!({"x_mm": x, "y_mm": y, "width_mm": w, "height_mm": h});
    refused(
        json!({"area": area(1000.0, 1000.0, 10.0, 10.0)}),
        "area (1000, 1000, 10, 10) mm is outside the board (10, 20, 60, 50) mm",
    );
    for a in [area(0.0, 0.0, 0.0, 5.0), area(20.0, 20.0, 5.0, -1.0)] {
        refused(
            json!({"area": a}),
            "area must have positive width and height",
        );
    }
    refused(json!({"area": {"x_mm": 1}}), "area needs the number y_mm");
    refused(
        json!({"layers": ["F.Cu", "Nope.Cu"]}),
        "layer 'Nope.Cu' not found; layers: F.Cu, B.Cu, F.SilkS, Edge.Cuts",
    );
    refused(json!({"layers": []}), "layers is empty");
    refused(
        json!({"scale": 500, "area": area(20.0, 20.0, 10.0, 4.0)}),
        "image would be 5000 x 2000 px; maximum is 2048 x 2048",
    );
    refused(json!({"scale": 0}), "scale must be above 0");
    // No picture was drawn.
    assert!(!s.dir.join("calls").exists());
}

/// C13: the copy of KiCad has another net name than the saved file, and the stand-in draws it.
#[test]
fn c13_the_live_board_is_shown() {
    let mut s = setup("c13");
    s.live = BOARD.replace("NAME", "LIVE");
    let (v, image) = one(&s.call("render_board_layers", json!({"scale": 10})));
    assert_eq!(v["source"], "live");
    assert!(drawn(&image, 260, 160), "the live board is filled");
}

fn check_sheets(s: &Setup) {
    let (v, all) = images(&s.call("render_schematic_all", json!({"scale": 4})));
    assert_eq!(all.len(), 3);
    let sheets = v["sheets"].as_array().unwrap();
    let list: Vec<&Value> = sheets.iter().map(|s| &s["sheet"]).collect();
    let want = json!([
        {"path": "/", "name": "demo", "page": "1"},
        {"path": "/ch1/", "name": "ch1", "page": "2"},
        {"path": "/ch2/", "name": "ch2", "page": "3"},
    ]);
    assert_eq!(json!(list), want);
    assert_eq!(v["source"], "saved file");
    let text = "schematic may have unsaved changes; the image shows the saved file";
    assert_eq!(v["warnings"], json!([text]));
    for (k, i) in all.iter().enumerate() {
        assert_eq!((i.width(), i.height()), (1188, 840));
        assert_eq!(
            (&sheets[k]["width_px"], &sheets[k]["height_px"]),
            (&json!(1188), &json!(840))
        );
        assert!(
            all[k + 1..].iter().all(|o| o.data() != i.data()),
            "image {k} is there twice"
        );
    }
    // One sheet, by all its names: the same image.
    for sheet in ["/ch1", "/ch1/", "ch1", "2"] {
        let (v, image) = one(&s.call(
            "render_schematic_sheet",
            json!({"sheet": sheet, "scale": 4}),
        ));
        assert_eq!(v["sheet"], want[1], "{sheet}");
        assert_eq!(image.data(), all[1].data(), "{sheet}");
    }
    let (v, image) = one(&s.call("render_schematic_sheet", json!({"sheet": "/"})));
    assert_eq!(v["warnings"], json!([text]));
    assert_eq!((image.width(), image.height()), (2048, 1448));
}

#[test]
fn c1_c3_c14_one_image_per_sheet() {
    let s = setup("c3");
    check_sheets(&s);
    // The stand-in drew black squares at 10, 110 and 210 mm.
    let (_, all) = images(&s.call("render_schematic_all", json!({"scale": 1})));
    for (k, i) in all.iter().enumerate() {
        let at = |n: u32| drawn(i, 35 + 100 * n, 35);
        assert_eq!([at(0), at(1), at(2)], [k == 0, k == 1, k == 2]);
    }
}

#[test]
fn c2_an_unknown_sheet_gives_the_list() {
    let s = setup("c2");
    let text = "sheet 'nope' not found; sheets: / (page 1), /ch1/ (page 2), /ch2/ (page 3)";
    s.refused(
        "render_schematic_sheet",
        json!({"sheet": "nope"}),
        -32602,
        text,
    );
}

/// KiCad 10.0.8 draws a schematic with a cut sheet below the root and says nothing.
fn check_cut(s: &Setup) {
    for name in ["amp.kicad_sch", "demo.kicad_sch"] {
        let file = s.project.join(name);
        let text = std::fs::read(&file).unwrap();
        std::fs::write(&file, &text[..text.len() / 2]).unwrap();
        let want = format!(
            "cannot read sheet {}: kicad-cli failed with exit code 3: Failed to load schematic",
            file.display()
        );
        s.refused("render_schematic_all", json!({}), -32009, &want);
        std::fs::write(&file, text).unwrap();
    }
}

#[test]
fn c4_c18_a_cut_sheet_is_an_error() {
    let s = setup("c4");
    check_cut(&s);
    std::fs::remove_file(s.project.join("amp.kicad_sch")).unwrap();
    let (code, text) = error(&s.call("render_schematic_all", json!({})));
    let start = format!(
        "cannot read sheet {}: ",
        s.project.join("amp.kicad_sch").display()
    );
    assert!(code == -32009 && text.starts_with(&start), "{text}");
}

/// A sheet file beside the project folder is in the copy too.
#[test]
fn sheets_outside_of_the_project_folder() {
    let s = setup("outside");
    let shared = s.dir.join("shared");
    std::fs::create_dir(&shared).unwrap();
    std::fs::rename(
        s.project.join("amp.kicad_sch"),
        shared.join("amp.kicad_sch"),
    )
    .unwrap();
    let root = s.project.join("demo.kicad_sch");
    let text = std::fs::read_to_string(&root).unwrap();
    std::fs::write(
        &root,
        text.replace("\"amp.kicad_sch\"", "\"../shared/amp.kicad_sch\""),
    )
    .unwrap();
    check_sheets(&s);
    // A sheet that contains itself ends.
    std::fs::write(
        &root,
        text.replace("\"amp.kicad_sch\"", "\"demo.kicad_sch\""),
    )
    .unwrap();
    let want = format!(
        "cannot read sheet {}: the sheet contains itself",
        root.display()
    );
    s.refused("render_schematic_all", json!({}), -32009, &want);
}

#[test]
fn c9_c10_3d() {
    let s = setup("c9");
    let args = json!({"side": "top", "zoom": 1, "rotation": "-45, 0, 45"});
    let (v, image) = one(&s.call("render_board_3d", args));
    assert_eq!((image.width(), image.height()), (1280, 960));
    assert_eq!((&v["source"], &v["side"]), (&json!("live"), &json!("top")));
    let calls = std::fs::read_to_string(s.dir.join("calls")).unwrap();
    assert!(
        calls.contains("--side top --zoom 1 --rotate -45,0,45 "),
        "{calls}"
    );
    let refused = |args: Value, text: &str| s.refused("render_board_3d", args, -32602, text);
    refused(
        json!({"side": "left-up"}),
        "side must be one of top, bottom, left, right, front, back",
    );
    refused(json!({"zoom": 0}), "zoom must be from 0.01 to 100");
    for r in ["1,2", "1,2,3,4", "a,b,c", "1,2,inf"] {
        refused(
            json!({"rotation": r}),
            "rotation must be three angles in degrees: X,Y,Z",
        );
    }
}

#[test]
fn c12_without_kicad_cli_or_document() {
    let mut s = setup("c12");
    s.cli = s.dir.join("none").into_os_string();
    let text = format!(
        "kicad-cli not found at {} (KICAD_CLI)",
        s.dir.join("none").display()
    );
    s.refused("render_board_layers", json!({}), -32002, &text);
    s.refused("render_schematic_all", json!({}), -32002, &text);
    s.open = false;
    for tool in [
        "render_board_layers",
        "render_board_3d",
        "render_schematic_all",
    ] {
        s.refused(tool, json!({}), -32008, "no open document");
    }
}

#[test]
#[ignore = "needs kicad-cli of KiCad 10 in KICAD_CLI"]
fn real_c5_only_the_area_is_shown() {
    check_area(&real("real-c5"));
}

#[test]
#[ignore = "needs kicad-cli of KiCad 10 in KICAD_CLI"]
fn real_c1_c3_c4_sheets() {
    let s = real("real-c3");
    check_sheets(&s);
    check_cut(&s);
    // Sheets in sheets, and a name with signs that no file name has.
    let root = s.project.join("demo.kicad_sch");
    let text = std::fs::read_to_string(&root).unwrap();
    std::fs::write(s.project.join("middle.kicad_sch"), &text).unwrap();
    let top = text
        .replace("\"amp.kicad_sch\"", "\"middle.kicad_sch\"")
        .replace("\"ch1\"", "\"a/b: ü\"");
    std::fs::write(&root, top).unwrap();
    let (v, all) = images(&s.call("render_schematic_all", json!({"scale": 1})));
    let sheets = v["sheets"].as_array().unwrap();
    let paths: Vec<&str> = sheets
        .iter()
        .map(|s| s["sheet"]["path"].as_str().unwrap())
        .collect();
    assert_eq!(all.len(), 7, "{paths:?}");
    assert!(paths.contains(&"/a/b: ü/ch2/"), "{paths:?}");
}

#[test]
#[ignore = "needs kicad-cli of KiCad 10 in KICAD_CLI"]
fn real_c9_3d() {
    let s = real("real-c9");
    let mut all = Vec::new();
    for args in [
        json!({}),
        json!({"side": "bottom"}),
        json!({"rotation": "-45,0,45"}),
    ] {
        let (_, image) = one(&s.call("render_board_3d", args));
        // Asked for 1280 x 960: KiCad 10.0.8 gives 1264 x 928. `one` checks the size in the answer.
        assert!((1200..=1280).contains(&image.width()), "{}", image.width());
        assert!((900..=960).contains(&image.height()), "{}", image.height());
        if let Some(dir) = std::env::var_os("LOHUWIKA_TEST_IMAGES") {
            let name = format!("3d-{}.png", all.len());
            image.save_png(Path::new(&dir).join(name)).unwrap();
        }
        let first = image.pixels()[0];
        let other = image.pixels().iter().filter(|p| **p != first).count();
        assert!(other > 10_000, "empty image: {other}");
        assert!(!all.contains(&image.data().to_vec()), "same image");
        all.push(image.data().to_vec());
    }
}
