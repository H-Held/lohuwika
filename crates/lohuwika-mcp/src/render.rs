// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Images of the design (LoHuWiKa#023): `render_schematic_sheet`, `render_schematic_all`,
//! `render_board_layers`, `render_board_3d` (level `read`).
//!
//! `kicad-cli` draws SVG, this module makes the PNG. It draws only copies in a private temporary
//! folder: the live board from KiCad, the saved schematic with all its sheets. `kicad-cli` writes a
//! `.kicad_prl` next to a file with a project, so it never gets a file of the user. Spec:
//! `docs/api/mcp.md`, "Tools of LoHuWiKa#023".

use crate::checks::{self, CheckConfig, TempDir};
use crate::error::McpError;
use crate::kicad::KicadClient;
use crate::kicad_cli;
use crate::schematic::{broken, listed, normal, plain, Schematic, Sheet};
use crate::server::Context;
use crate::tools::{with_images, Component, Kind, Level, Param, Tool};
use lohuwika_layout::board;
use resvg::{tiny_skia, usvg};
use serde_json::{json, Map, Value};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

type R<T> = Result<T, McpError>;

/// Largest width and height of an image.
pub const MAX_PX: u32 = 2048;
/// Longer side of a board image without `scale`.
const BOARD_PX: u32 = 1024;
/// Size of a 3D image.
const SIZE_3D: (u32, u32) = (1280, 960);
/// Around the outline when no area is given.
const MARGIN_MM: f64 = 1.0;
const DEFAULT_LAYERS: [&str; 4] = ["F.Cu", "B.Cu", "F.SilkS", "Edge.Cuts"];
/// `--side` of `kicad-cli pcb render`.
const SIDES: [&str; 6] = ["top", "bottom", "left", "right", "front", "back"];
const UNSAVED: &str = "schematic may have unsaved changes; the image shows the saved file";

/// The render tools.
#[must_use]
pub fn tools(cfg: &CheckConfig) -> Vec<Tool> {
    let p = |name, kind, required, description| Param {
        name,
        kind,
        required,
        description,
    };
    let scale = || {
        p(
            "scale",
            Kind::Num,
            false,
            "Pixels per mm. Default: as large as useful. An image has at most 2048 x 2048 px.",
        )
    };
    let tool = |name, description, params, run: fn(&CheckConfig, &Context, &Args) -> R<Value>| {
        let cfg = cfg.clone();
        Tool {
            name,
            description,
            level: Level::Read,
            // KiCad is checked in the handler: the argument check comes first.
            needs: &[],
            params,
            handler: Arc::new(move |ctx, args| run(&cfg, ctx, args)),
        }
    };
    vec![
        tool(
            "render_schematic_sheet",
            "Image (PNG) of one sheet of the saved schematic of the project open in KiCad.",
            vec![
                p(
                    "sheet",
                    Kind::Str,
                    true,
                    "Path (/ for the root, /power/), page number or name of the sheet.",
                ),
                scale(),
            ],
            schematic_sheet,
        ),
        tool(
            "render_schematic_all",
            "Images (PNG) of all sheets of the saved schematic of the project open in KiCad, one \
             per sheet, and the list of the sheets.",
            vec![scale()],
            schematic_all,
        ),
        tool(
            "render_board_layers",
            "Image (PNG) of layers of the board open in KiCad, with unsaved changes, seen from \
             the front. With area only this part, zoomed in.",
            vec![
                p(
                    "layers",
                    Kind::StrList,
                    false,
                    "Layers, for example F.Cu and Edge.Cuts. Default: F.Cu, B.Cu, F.SilkS, \
                     Edge.Cuts.",
                ),
                p(
                    "area",
                    Kind::Object,
                    false,
                    "Part of the board in board coordinates: x_mm, y_mm (upper left corner), \
                     width_mm, height_mm. Default: the whole board.",
                ),
                scale(),
            ],
            board_layers,
        ),
        tool(
            "render_board_3d",
            "3D image (PNG) of the board open in KiCad, with unsaved changes.",
            vec![
                p(
                    "side",
                    Kind::Str,
                    false,
                    "top (default), bottom, left, right, front or back.",
                ),
                p("zoom", Kind::Num, false, "Zoom of the camera, default 1."),
                p(
                    "rotation",
                    Kind::Str,
                    false,
                    "Rotation of the board in degrees, X,Y,Z, for example -45,0,45.",
                ),
            ],
            board_3d,
        ),
    ]
}

type Args = Map<String, Value>;

fn failed(text: impl Into<String>) -> McpError {
    McpError::check_failed(text)
}

fn invalid(text: impl Into<String>) -> McpError {
    McpError::invalid_params(text)
}

// ---------------------------------------------------------------------------------------
// Image

/// Part of a drawing in mm: left, top, width, height.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Area {
    fn json(&self) -> Value {
        json!({"x_mm": self.x, "y_mm": self.y, "width_mm": self.w, "height_mm": self.h})
    }
}

/// `scale` of the call: pixels per mm.
fn scale_arg(args: &Args) -> R<Option<f64>> {
    match args.get("scale").and_then(Value::as_f64) {
        Some(s) if s > 0.0 && s.is_finite() => Ok(Some(s)),
        Some(_) => Err(invalid("scale must be above 0")),
        None => Ok(None),
    }
}

/// Pixels of `area`; without `scale` the longer side gets `longest`.
fn pixels(area: &Area, scale: Option<f64>, longest: u32) -> R<(u32, u32)> {
    let scale = scale.unwrap_or_else(|| f64::from(longest) / area.w.max(area.h));
    let (w, h) = ((area.w * scale).round(), (area.h * scale).round());
    let (w, h) = (w.max(1.0), h.max(1.0));
    let most = f64::from(MAX_PX);
    if w > most || h > most {
        return Err(invalid(format!(
            "image would be {w} x {h} px; maximum is {MAX_PX} x {MAX_PX}"
        )));
    }
    Ok((w as u32, h as u32))
}

/// Start tag of the document.
fn root_tag(svg: &str) -> Option<(usize, usize)> {
    let start = svg.find("<svg")?;
    Some((start, start + svg[start..].find('>')?))
}

/// Value of the attribute `name` in `tag`: its place with the name, and the text.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<(usize, usize, &'a str)> {
    let start = tag.find(&format!(" {name}=\""))? + 1;
    let value = start + name.len() + 2;
    let end = value + tag[value..].find('"')?;
    Some((start, end + 1, &tag[value..end]))
}

/// The whole drawing: `viewBox`, in KiCad's files in mm.
fn view_box(svg: &str) -> Option<Area> {
    let (a, b) = root_tag(svg)?;
    let (_, _, text) = attribute(&svg[a..b], "viewBox")?;
    let v: Vec<f64> = text.split(' ').map_while(|t| t.parse().ok()).collect();
    match v[..] {
        [x, y, w, h] if w > 0.0 && h > 0.0 => Some(Area { x, y, w, h }),
        _ => None,
    }
}

/// `svg` that shows exactly `area` on `px` pixels.
fn with_view(svg: &str, area: &Area, px: (u32, u32)) -> Option<String> {
    let (a, b) = root_tag(svg)?;
    let mut tag = svg[a..b].to_owned();
    for (name, value) in [
        ("width", px.0.to_string()),
        ("height", px.1.to_string()),
        (
            "viewBox",
            format!("{} {} {} {}", area.x, area.y, area.w, area.h),
        ),
    ] {
        let (from, to, _) = attribute(&tag, name)?;
        tag.replace_range(from..to, &format!("{name}=\"{value}\""));
    }
    // The pixels are whole numbers: the last half pixel must not shift the image.
    tag.push_str(" preserveAspectRatio=\"none\"");
    Some(format!("{}{tag}{}", &svg[..a], &svg[b..]))
}

/// PNG of `area` of the drawing on white.
fn png(svg: &str, area: &Area, px: (u32, u32)) -> R<Vec<u8>> {
    let unreadable = |e: String| failed(format!("cannot read the SVG of kicad-cli: {e}"));
    let svg = with_view(svg, area, px).ok_or_else(|| unreadable("no size".into()))?;
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())
        .map_err(|e| unreadable(e.to_string()))?;
    let mut image =
        tiny_skia::Pixmap::new(px.0, px.1).ok_or_else(|| failed("no memory for the image"))?;
    image.fill(tiny_skia::Color::WHITE);
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut image.as_mut());
    image
        .encode_png()
        .map_err(|e| failed(format!("cannot write the PNG: {e}")))
}

/// Width and height of a PNG file.
fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let number = |at: usize| Some(u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?));
    let magic = png.starts_with(b"\x89PNG\r\n\x1a\n") && png.get(12..16)? == b"IHDR";
    if !magic {
        return None;
    }
    Some((number(16)?, number(20)?))
}

// ---------------------------------------------------------------------------------------
// kicad-cli

struct Cli<'a> {
    cfg: &'a CheckConfig,
    bin: PathBuf,
    version: String,
}

impl<'a> Cli<'a> {
    fn find(cfg: &'a CheckConfig, k: &KicadClient) -> R<Self> {
        let bin = checks::find_cli(cfg, k)?;
        let root = &cfg.temp_root;
        let out = kicad_cli::run(&bin, &[OsStr::new("version")], root, cfg.timeout);
        let version = out.map(|o| o.stdout.trim().to_owned()).unwrap_or_default();
        Ok(Self { cfg, bin, version })
    }

    /// Run it; the arguments as text for the answer.
    fn run(&self, what: &str, args: &[&OsStr], cwd: &Path) -> R<Vec<String>> {
        checks::run_checked(self.cfg, what, &self.bin, args, cwd, &[0])?;
        let text = args.iter().map(|a| a.to_string_lossy().into_owned());
        Ok(text.collect())
    }

    /// The answer about one image.
    fn answer(&self, args: &[String], area: Option<&Area>, px: (u32, u32), source: &str) -> Value {
        json!({
            "kicad_version": self.version,
            "arguments": args,
            "area": area.map(Area::json),
            "width_px": px.0,
            "height_px": px.1,
            "source": source,
        })
    }
}

fn read(path: &Path) -> R<String> {
    std::fs::read_to_string(path).map_err(|e| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        failed(format!("cannot read {name}: {e}"))
    })
}

// ---------------------------------------------------------------------------------------
// Schematic

/// The saved schematic of the open project, copied and drawn by `kicad-cli`.
struct Drawn<'a> {
    cli: Cli<'a>,
    schematic: Schematic,
    /// Name of the root file without ending.
    root: String,
    arguments: Vec<String>,
    /// Plain name and path of every SVG file.
    files: Vec<(String, PathBuf)>,
    _tmp: TempDir,
}

fn svg_args<'a>(
    kind: &'static str,
    more: &[&'a OsStr],
    out: &'a Path,
    file: &'a Path,
) -> Vec<&'a OsStr> {
    let mut args: Vec<&OsStr> = [kind, "export", "svg"].map(OsStr::new).to_vec();
    args.extend(more);
    args.extend([OsStr::new("--output"), out.as_os_str(), file.as_os_str()]);
    args
}

impl<'a> Drawn<'a> {
    fn new(cfg: &'a CheckConfig, ctx: &Context, wanted: Option<&str>) -> R<(Self, Option<Sheet>)> {
        ctx.require(Component::Kicad)?;
        let k = &ctx.kicad;
        let file = normal(&checks::saved_schematic(k)?);
        let cli = Cli::find(cfg, k)?;
        let tmp = TempDir::create(&cfg.temp_root, "render").map_err(McpError::check_failed)?;
        let out = tmp.0.join("svg");
        let schematic =
            Schematic::read(&file).map_err(|bad| broken(cfg, &cli.bin, &tmp.0, &bad))?;
        let sheet = wanted
            .map(|w| find_sheet(&schematic.sheets, w))
            .transpose()?;
        let copy = schematic.copy(&tmp.0.join("project"))?;
        let args = svg_args("sch", &[], &out, &copy);
        let arguments = cli.run("the image", &args, &tmp.0)?;
        let files = std::fs::read_dir(&out).into_iter().flatten().flatten();
        let files = files
            .map(|e| e.path())
            .map(|p| {
                (
                    plain(&p.file_stem().unwrap_or_default().to_string_lossy()),
                    p,
                )
            })
            .collect();
        let root = file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let drawn = Self {
            cli,
            schematic,
            root,
            arguments,
            files,
            _tmp: tmp,
        };
        Ok((drawn, sheet))
    }

    /// Image of `sheet` and the answer about it.
    fn image(&self, sheet: &Sheet, scale: Option<f64>) -> R<(Value, Vec<u8>)> {
        let stem = sheet.stem(&self.root);
        // `a-b` below the root and `b` below `a` get one file name from KiCad.
        let same = |s: &&Sheet| s.stem(&self.root) == stem;
        if self.schematic.sheets.iter().filter(same).count() > 1 {
            let text = format!("two sheets have the image name '{stem}'; rename one of them");
            return Err(failed(text));
        }
        let file =
            self.files.iter().find(|f| f.0 == stem).ok_or_else(|| {
                failed(format!("kicad-cli made no image of sheet {}", sheet.path()))
            })?;
        let svg = read(&file.1)?;
        let area =
            view_box(&svg).ok_or_else(|| failed("cannot read the SVG of kicad-cli: no size"))?;
        let px = pixels(&area, scale, MAX_PX)?;
        let mut v = self
            .cli
            .answer(&self.arguments, Some(&area), px, "saved file");
        v["sheet"] = json!({
            "path": sheet.path(),
            "name": sheet.names.last().unwrap_or(&self.root),
            "page": sheet.page,
        });
        Ok((v, png(&svg, &area, px)?))
    }
}

/// The sheet with the path, page or name `wanted`, in this order.
fn find_sheet(sheets: &[Sheet], wanted: &str) -> R<Sheet> {
    let path = format!("/{}/", wanted.trim_matches('/')).replace("//", "/");
    let name = |s: &&Sheet| s.names.last().is_some_and(|n| n == wanted);
    let by_path = sheets
        .iter()
        .filter(|s| wanted.starts_with('/') && s.path() == path);
    let by_page = sheets.iter().filter(|s| s.page == wanted);
    for found in [
        by_path.collect::<Vec<_>>(),
        by_page.collect(),
        sheets.iter().filter(name).collect(),
    ] {
        match found[..] {
            [] => {}
            [one] => return Ok(one.clone()),
            _ => {
                let text = format!(
                    "sheet '{wanted}' is there more than once; sheets: {}",
                    listed(sheets)
                );
                return Err(invalid(text));
            }
        }
    }
    Err(invalid(format!(
        "sheet '{wanted}' not found; sheets: {}",
        listed(sheets)
    )))
}

fn schematic_sheet(cfg: &CheckConfig, ctx: &Context, args: &Args) -> R<Value> {
    let scale = scale_arg(args)?;
    let wanted = args
        .get("sheet")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let (drawn, sheet) = Drawn::new(cfg, ctx, Some(wanted))?;
    let sheet = sheet.ok_or_else(|| McpError::internal("internal error: no sheet"))?;
    let (mut v, image) = drawn.image(&sheet, scale)?;
    v["warnings"] = json!([UNSAVED]);
    Ok(with_images(v, &[image]))
}

fn schematic_all(cfg: &CheckConfig, ctx: &Context, args: &Args) -> R<Value> {
    let scale = scale_arg(args)?;
    let (drawn, _) = Drawn::new(cfg, ctx, None)?;
    let all = drawn.schematic.sheets.iter().map(|s| drawn.image(s, scale));
    let (sheets, images): (Vec<Value>, Vec<Vec<u8>>) =
        all.collect::<R<Vec<_>>>()?.into_iter().unzip();
    let v = json!({"sheets": sheets, "source": "saved file", "warnings": [UNSAVED]});
    Ok(with_images(v, &images))
}

// ---------------------------------------------------------------------------------------
// Board

/// Copy of the live board.
struct LiveBoard<'a> {
    cli: Cli<'a>,
    tmp: TempDir,
    copy: PathBuf,
    layers: Vec<String>,
    /// Box of `Edge.Cuts`.
    outline: Option<Area>,
}

impl<'a> LiveBoard<'a> {
    fn save(cfg: &'a CheckConfig, ctx: &Context) -> R<Self> {
        ctx.require(Component::Kicad)?;
        let k = &ctx.kicad;
        let (doc, name) = checks::open_pcb(k)?;
        let cli = Cli::find(cfg, k)?;
        let (tmp, copy) = checks::save_board_copy(k, &doc, &name, &cfg.temp_root)?;
        let (board, _) = board::read(&copy).map_err(|e| failed(e.message))?;
        let outline = board.outline.map(|b| Area {
            x: b.min.0,
            y: b.min.1,
            w: b.max.0 - b.min.0,
            h: b.max.1 - b.min.1,
        });
        Ok(Self {
            cli,
            tmp,
            copy,
            layers: board.layers.into_iter().map(|l| l.name).collect(),
            outline,
        })
    }
}

/// `area` of the call.
fn area_arg(args: &Args) -> R<Option<Area>> {
    let Some(given) = args.get("area").and_then(Value::as_object) else {
        return Ok(None);
    };
    let known = ["x_mm", "y_mm", "width_mm", "height_mm"];
    if let Some(k) = given.keys().find(|k| !known.contains(&k.as_str())) {
        return Err(invalid(format!("unknown key '{k}' in 'area'")));
    }
    let number = |key: &str| {
        let v = given.get(key).and_then(Value::as_f64);
        v.filter(|v| v.abs() <= 1e5)
            .ok_or_else(|| invalid(format!("area needs the number {key}")))
    };
    let area = Area {
        x: number("x_mm")?,
        y: number("y_mm")?,
        w: number("width_mm")?,
        h: number("height_mm")?,
    };
    if area.w <= 0.0 || area.h <= 0.0 {
        return Err(invalid("area must have positive width and height"));
    }
    Ok(Some(area))
}

/// `a` with at most four decimals.
fn short(a: f64) -> f64 {
    (a * 1e4).round() / 1e4
}

fn board_layers(cfg: &CheckConfig, ctx: &Context, args: &Args) -> R<Value> {
    let (scale, area) = (scale_arg(args)?, area_arg(args)?);
    let given = args.get("layers").and_then(Value::as_array);
    let layers: Option<Vec<&str>> = given.map(|l| l.iter().filter_map(Value::as_str).collect());
    if layers.as_ref().is_some_and(Vec::is_empty) {
        return Err(invalid("layers is empty"));
    }
    let b = LiveBoard::save(cfg, ctx)?;
    let known = |l: &str| b.layers.iter().any(|k| k == l);
    let layers =
        layers.unwrap_or_else(|| DEFAULT_LAYERS.into_iter().filter(|l| known(l)).collect());
    if let Some(l) = layers.iter().find(|l| !known(l)) {
        let text = format!("layer '{l}' not found; layers: {}", b.layers.join(", "));
        return Err(invalid(text));
    }
    let area = match (area, b.outline) {
        (Some(a), Some(o)) => {
            if a.x > o.x + o.w || a.y > o.y + o.h || a.x + a.w < o.x || a.y + a.h < o.y {
                let [x0, y0, x1, y1] = [o.x, o.y, o.x + o.w, o.y + o.h].map(short);
                return Err(invalid(format!(
                    "area ({}, {}, {}, {}) mm is outside the board ({x0}, {y0}, {x1}, {y1}) mm",
                    a.x, a.y, a.w, a.h
                )));
            }
            a
        }
        (Some(a), None) => a,
        (None, Some(o)) => Area {
            x: short(o.x - MARGIN_MM),
            y: short(o.y - MARGIN_MM),
            w: short(o.w + 2.0 * MARGIN_MM),
            h: short(o.h + 2.0 * MARGIN_MM),
        },
        (None, None) => {
            return Err(invalid(
                "the board has no outline on Edge.Cuts; give an area",
            ));
        }
    };
    let px = pixels(&area, scale, BOARD_PX)?;
    let out = b.tmp.0.join("board.svg");
    let list = layers.join(",");
    // Mode 1: the coordinates of the drawing are those of the board, in mm.
    let more = [
        "--mode-single",
        "--page-size-mode",
        "1",
        "--exclude-drawing-sheet",
        "--layers",
        &list,
    ]
    .map(OsStr::new);
    let args = svg_args("pcb", &more, &out, &b.copy);
    let arguments = b.cli.run("the image", &args, &b.tmp.0)?;
    let image = png(&read(&out)?, &area, px)?;
    let mut v = b.cli.answer(&arguments, Some(&area), px, "live");
    v["layers"] = json!(layers);
    v["warnings"] = json!([]);
    Ok(with_images(v, &[image]))
}

fn board_3d(cfg: &CheckConfig, ctx: &Context, args: &Args) -> R<Value> {
    let side = args.get("side").and_then(Value::as_str).unwrap_or("top");
    if !SIDES.contains(&side) {
        return Err(invalid(format!("side must be one of {}", SIDES.join(", "))));
    }
    let zoom = args.get("zoom").and_then(Value::as_f64).unwrap_or(1.0);
    if !(0.01..=100.0).contains(&zoom) {
        return Err(invalid("zoom must be from 0.01 to 100"));
    }
    let rotation = args
        .get("rotation")
        .and_then(Value::as_str)
        .unwrap_or("0,0,0");
    let angles: Vec<f64> = rotation
        .split(',')
        .map_while(|t| t.trim().parse().ok())
        .filter(|a: &f64| a.is_finite())
        .collect();
    if angles.len() != 3 || rotation.split(',').count() != 3 {
        return Err(invalid("rotation must be three angles in degrees: X,Y,Z"));
    }
    let b = LiveBoard::save(cfg, ctx)?;
    let out = b.tmp.0.join("board.png");
    let [width, height] = [SIZE_3D.0, SIZE_3D.1].map(|v| v.to_string());
    let zoom = zoom.to_string();
    let rotate = format!("{},{},{}", angles[0], angles[1], angles[2]);
    let mut list: Vec<&OsStr> = [
        "pcb",
        "render",
        "--side",
        side,
        "--zoom",
        &zoom,
        "--rotate",
        &rotate,
        "--width",
        &width,
        "--height",
        &height,
        "--background",
        "opaque",
        "--output",
    ]
    .map(OsStr::new)
    .to_vec();
    list.extend([out.as_os_str(), b.copy.as_os_str()]);
    let arguments = b.cli.run("the image", &list, &b.tmp.0)?;
    let image = std::fs::read(&out).map_err(|e| failed(format!("cannot read board.png: {e}")))?;
    let px = png_size(&image).ok_or_else(|| failed("kicad-cli made no PNG"))?;
    let mut v = b.cli.answer(&arguments, b.outline.as_ref(), px, "live");
    v["side"] = json!(side);
    v["warnings"] = json!([]);
    Ok(with_images(v, &[image]))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const SVG: &str = "<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"\n  width=\"20mm\" height=\"10mm\" viewBox=\"0.0000 0.0000 20.0000 10.0000\">\n<g style=\"stroke-width:0.1\"><rect x=\"-4\" y=\"2\" width=\"6\" height=\"4\" fill=\"#ff0000\"/></g></svg>";

    fn color(png: &[u8], x: u32, y: u32) -> [u8; 3] {
        let p = tiny_skia::Pixmap::decode_png(png).unwrap();
        let c = p.pixel(x, y).unwrap();
        [c.red(), c.green(), c.blue()]
    }

    /// The red box goes from -4 to 2 and 2 to 6 mm: also the part left of the page is drawn.
    #[test]
    fn the_image_shows_exactly_the_area() {
        let area = Area {
            x: -5.0,
            y: 0.0,
            w: 10.0,
            h: 8.0,
        };
        let image = png(SVG, &area, (100, 80)).unwrap();
        assert_eq!(png_size(&image), Some((100, 80)));
        let (red, white) = ([255, 0, 0], [255, 255, 255]);
        for (x, y, want) in [
            (8, 40, white),
            (11, 40, red),
            (68, 40, red),
            (71, 40, white),
            (40, 18, white),
            (40, 21, red),
            (40, 58, red),
            (40, 61, white),
        ] {
            assert_eq!(color(&image, x, y), want, "{x} {y}");
        }
    }

    #[test]
    fn the_size_has_a_limit() {
        let area = Area {
            x: 0.0,
            y: 0.0,
            w: 50.0,
            h: 40.0,
        };
        assert_eq!(pixels(&area, None, 1000).unwrap(), (1000, 800));
        assert_eq!(pixels(&area, Some(40.96), 1).unwrap(), (2048, 1638));
        let text = "image would be 5000 x 4000 px; maximum is 2048 x 2048";
        assert_eq!(pixels(&area, Some(100.0), 1).unwrap_err().message, text);
    }

    #[test]
    fn files_without_a_size_are_refused() {
        assert_eq!(view_box("<svg width=\"1\">"), None);
        assert_eq!(view_box("no svg"), None);
        let area = Area {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        };
        let text = "cannot read the SVG of kicad-cli: no size";
        assert_eq!(png("<svg/>", &area, (1, 1)).unwrap_err().message, text);
        assert_eq!(png_size(b"\x89PNG"), None);
        assert_eq!(png_size(b"GIF89a"), None);
    }

    fn sheet(names: &[&str], page: &str) -> Sheet {
        Sheet {
            names: names.iter().map(|n| (*n).to_owned()).collect(),
            page: page.to_owned(),
        }
    }

    #[test]
    fn a_sheet_is_found_by_path_page_and_name() {
        let all = [
            sheet(&[], "1"),
            sheet(&["amp"], "2"),
            sheet(&["amp", "in"], "3"),
            sheet(&["out", "in"], "4"),
        ];
        for (wanted, page) in [
            ("/", "1"),
            ("/amp", "2"),
            ("/amp/", "2"),
            ("amp", "2"),
            ("3", "3"),
            ("/out/in", "4"),
        ] {
            assert_eq!(find_sheet(&all, wanted).unwrap().page, page, "{wanted}");
        }
        let list = "sheets: / (page 1), /amp/ (page 2), /amp/in/ (page 3), /out/in/ (page 4)";
        let text = format!("sheet 'nope' not found; {list}");
        assert_eq!(find_sheet(&all, "nope").unwrap_err().message, text);
        let text = format!("sheet 'in' is there more than once; {list}");
        assert_eq!(find_sheet(&all, "in").unwrap_err().message, text);
        assert_eq!(all[2].stem("a:b"), "a_b-amp-in");
    }
}
