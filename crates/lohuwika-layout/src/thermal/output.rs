// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Results of `thermal` (LoHuWiKa#037 R5, R8): CSV with one row per step, images, viewer, JSON.

use std::fs::File;
use std::io::Write;
use std::path::Path;

use crate::board::Board;
use crate::dc::raster::Grid;
use crate::dc::{self, Painted, Solution};
use crate::field::{self, Field};
use crate::json::J;
use crate::{png, LayoutError, ToolOutput};

use super::{setup, time_text, Request, State, Thermal, Totals};

/// Most images of one run.
pub const MAX_IMAGES: usize = 10_000;
/// Most temperatures in the viewer: about 270 MB.
pub const MAX_VIEW_VALUES: usize = 50_000_000;
/// Saved states of a run without `save_every`, besides t = 0.
const SAVED: f64 = 10.0;
/// White rows between two layers of an image.
const GAP: usize = 4;

/// Number of times 0, `every`, 2 · `every`, ... up to `t_end`.
fn times(t_end: f64, every: f64) -> usize {
    ((t_end / every + 1e-9).floor() as usize).saturating_add(1)
}

/// File names of the images of a run, in the folder of `--png-dir`.
pub fn image_names(t_end: f64, every: f64) -> Vec<String> {
    let n = times(t_end, every).min(MAX_IMAGES);
    (0..n).map(image_name).collect()
}

fn image_name(k: usize) -> String {
    format!("thermal_{k:04}.png")
}

/// Has the time `t` reached the `k`-th multiple of `every`?
fn due(t: f64, k: usize, every: f64) -> bool {
    t >= k as f64 * every - 1e-9 * every
}

pub(crate) fn cannot_write(path: &Path, e: &std::io::Error) -> LayoutError {
    LayoutError::input("E0904", format!("cannot write '{}': {e}", path.display()))
}

/// One saved state for the viewer.
struct Frame {
    t_s: Option<f64>,
    temperature: Vec<f32>,
    parts: Vec<f64>,
}

/// Writes the files while the run goes on, and collects what the JSON needs.
pub(crate) struct Files<'a> {
    thermal: &'a Thermal<'a>,
    request: &'a Request<'a>,
    save_every: f64,
    csv: Option<File>,
    images: Vec<J>,
    frames: Vec<Frame>,
    /// Entries of `times`.
    saved: Vec<J>,
    saved_steps: usize,
    /// Hottest state so far.
    max: Option<(f64, usize, Option<f64>)>,
    /// Currents of the ports and parts at t = 0.
    start: Vec<(String, f64)>,
}

/// Name and current of every port and part.
fn currents(s: Option<&Solution>) -> Vec<(String, f64)> {
    let Some(s) = s else {
        return Vec::new();
    };
    let ports = s.ports.iter().map(|p| (p.name.clone(), p.current_a));
    let elements = s.elements.iter().map(|e| (e.name.clone(), e.current_a));
    ports.chain(elements).collect()
}

/// A CSV field; a pad number may hold a comma.
fn quoted(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

impl<'a> Files<'a> {
    /// Checks the sizes before anything is calculated or written.
    pub fn new(thermal: &'a Thermal<'a>, request: &'a Request<'a>) -> Result<Self, LayoutError> {
        let set = &thermal.cfg.thermal;
        let end = request.t_end.unwrap_or(0.0);
        let save_every = set.save_every.unwrap_or((end / SAVED).max(set.dt));
        for (what, every) in [
            ("save_every", Some(save_every)),
            ("--png-every", request.png.map(|p| p.0)),
        ] {
            if every.is_some_and(|v| v < set.dt) {
                return Err(setup(format!("{what} must not be below dt ({} s)", set.dt)));
            }
        }
        if let Some((every, _)) = request.png {
            let n = times(end, every);
            if n > MAX_IMAGES {
                return Err(setup(format!("{n} images; raise --png-every")));
            }
        }
        if request.view.is_some() {
            let states = times(end, save_every).saturating_add(1 + usize::from(request.steady));
            let n = states.saturating_mul(thermal.grid().cells());
            if n > MAX_VIEW_VALUES {
                let what = format!("the view needs {n} temperatures; raise save_every or grid_mm");
                return Err(setup(what));
            }
        }
        Ok(Files {
            thermal,
            request,
            save_every,
            csv: None,
            images: Vec::new(),
            frames: Vec::new(),
            saved: Vec::new(),
            saved_steps: 0,
            max: None,
            start: Vec::new(),
        })
    }

    /// Take one state; t = 0 comes first.
    pub fn visit(&mut self, s: &State) -> Result<(), LayoutError> {
        let (max, cell) = s.hottest();
        if s.t_s == Some(0.0) {
            self.start = currents(s.current.as_ref());
            if self.request.view.is_some() {
                // A wrong [field] ref_net shows before the long run.
                current_field(self.thermal, s)?;
            }
            if let Some(path) = self.request.csv {
                let file = File::create(path).map_err(|e| cannot_write(path, &e))?;
                self.csv = Some(file);
                let header = self.header();
                self.line(&header)?;
            }
            if let Some((_, dir)) = self.request.png {
                std::fs::create_dir_all(dir).map_err(|e| cannot_write(dir, &e))?;
            }
        }
        if self.max.map_or(true, |m| max > m.0) {
            self.max = Some((max, cell, s.t_s));
        }
        if self.csv.is_some() {
            let row = self.row(s, max, cell);
            self.line(&row)?;
        }
        if let (Some((every, dir)), Some(t)) = (self.request.png, s.t_s) {
            let k = self.images.len();
            if due(t, k, every) && k < times(self.request.t_end.unwrap_or(0.0), every) {
                let name = image_name(k);
                let bytes = self.image(&s.temperature);
                dc::write_coded(&dir.join(&name), &bytes, "E0904")?;
                self.images
                    .push(J::obj([("name", J::Str(name)), ("t_s", J::Num(t))]));
            }
        }
        let wanted = s.t_s.map_or(true, |t| {
            Some(t) == self.request.t_end || due(t, self.saved_steps, self.save_every)
        });
        if wanted {
            self.saved_steps += 1;
            let mut entry = self.place(cell);
            entry.push(("t_s", J::opt_num(s.t_s)));
            entry.push(("max_c", J::Num(max)));
            self.saved.push(object(entry));
            if self.request.view.is_some() {
                let parts = self.thermal.parts.iter();
                self.frames.push(Frame {
                    t_s: s.t_s,
                    temperature: s.temperature.iter().map(|t| *t as f32).collect(),
                    parts: parts
                        .map(|p| self.thermal.mean(&s.temperature, &p.cells))
                        .collect(),
                });
            }
        }
        Ok(())
    }

    /// Write one line in one piece: a run that stops leaves no half line.
    fn line(&mut self, fields: &[String]) -> Result<(), LayoutError> {
        let (Some(file), Some(path)) = (&mut self.csv, self.request.csv) else {
            return Ok(());
        };
        let line = fields.join(",") + "\n";
        file.write_all(line.as_bytes())
            .map_err(|e| cannot_write(path, &e))
    }

    fn header(&self) -> Vec<String> {
        let fixed = [
            "t_s",
            "max_c",
            "max_layer",
            "max_x_mm",
            "max_y_mm",
            "electrical_j",
            "joule_j",
            "parts_j",
            "stored_j",
            "convection_j",
            "radiation_j",
            "fixed_j",
            "energy_error",
        ];
        let pads = self.thermal.pads.iter().map(|p| &p.0);
        let named = pads.chain(self.thermal.parts.iter().map(|p| &p.name));
        let currents = self
            .start
            .iter()
            .map(|(name, _)| quoted(&format!("I({name})")));
        let named = named.map(|name| quoted(&format!("T({name})")));
        let fixed = fixed.map(str::to_owned).into_iter();
        fixed.chain(currents).chain(named).collect()
    }

    fn row(&self, s: &State, max: f64, cell: usize) -> Vec<String> {
        let g = self.thermal.grid();
        let (l, ix, iy) = g.split(cell);
        let (x, y) = g.centre(ix, iy);
        let b = &s.balance;
        let mut row = vec![
            s.t_s.map_or("inf".to_owned(), time_text),
            format!("{max:.4}"),
            quoted(&g.layers[l]),
            format!("{x:.4}"),
            format!("{y:.4}"),
        ];
        let numbers = [
            b.electrical,
            s.joule,
            b.parts,
            b.stored,
            b.convection,
            b.radiation,
            b.fixed,
            b.error(),
        ];
        let currents = currents(s.current.as_ref());
        let numbers = numbers.into_iter().chain(currents.iter().map(|c| c.1));
        row.extend(numbers.map(|v| format!("{v:.9e}")));
        let pads = self.thermal.pads.iter().map(|p| &p.1);
        let cells = pads.chain(self.thermal.parts.iter().map(|p| &p.cells));
        row.extend(cells.map(|c| format!("{:.4}", self.thermal.mean(&s.temperature, c))));
        row
    }

    /// Layer and position of a cell.
    fn place(&self, cell: usize) -> Vec<(&'static str, J)> {
        let g = self.thermal.grid();
        let (l, ix, iy) = g.split(cell);
        let (x, y) = g.centre(ix, iy);
        vec![
            ("layer", J::str(&g.layers[l])),
            ("x_mm", J::Num(x)),
            ("y_mm", J::Num(y)),
        ]
    }

    /// All layers one below the other: blue (low), white, red (high); grey beside the board.
    fn image(&self, t: &[f64]) -> Vec<u8> {
        image(self.thermal.grid(), t, self.thermal.cfg.thermal.png_range_c)
    }

    /// Write the viewer and build the JSON results.
    pub fn finish(self, last: &State, totals: &Totals) -> Result<ToolOutput, LayoutError> {
        let thermal = self.thermal;
        let g = thermal.grid();
        let mut warnings = thermal.warnings.clone();
        if let Some(s) = &last.current {
            let new = s.warnings.iter().filter(|w| !thermal.warnings.contains(w));
            warnings.extend(new.cloned());
        }
        if let Some(path) = self.request.view {
            let (solution, field) = current_field(thermal, last)?;
            let html = field::viewer(thermal.board, &solution, &field, Some(self.overlay()));
            warnings.extend(field::size_warning(html.len()));
            dc::write_coded(path, html.as_bytes(), "E0904")?;
        }
        let named = |list: Vec<(&String, &Vec<usize>)>| {
            let mut list: Vec<(&String, f64)> = list
                .into_iter()
                .map(|(n, cells)| (n, thermal.mean(&last.temperature, cells)))
                .collect();
            // Hottest first; the lists are in natural order.
            list.sort_by(|a, b| b.1.total_cmp(&a.1));
            let entry = |(n, t): (&String, f64)| {
                J::obj([("name", J::str(n)), ("temperature_c", J::Num(t))])
            };
            J::Arr(list.into_iter().map(entry).collect())
        };
        let now = currents(last.current.as_ref());
        let current = now.iter().zip(&self.start).map(|((name, i), (_, start))| {
            J::obj([
                ("name", J::str(name)),
                ("current_a", J::Num(*i)),
                ("start_current_a", J::Num(*start)),
            ])
        });
        let (max, cell, t_s) = self.max.expect("a state at t = 0");
        let mut hottest = self.place(cell);
        hottest.push(("t_s", J::opt_num(t_s)));
        let transient = self.request.t_end.is_some();
        let steady = self.request.steady;
        let set = &thermal.cfg.thermal;
        let results = J::obj([
            (
                "grid",
                J::obj([
                    ("grid_mm", J::Num(g.h)),
                    ("nx", J::count(g.nx)),
                    ("ny", J::count(g.ny)),
                    ("layers", J::count(g.layers.len())),
                ]),
            ),
            ("ambient_c", J::Num(set.ambient_c)),
            ("dt_s", J::Num(set.dt)),
            ("steps", J::count(totals.steps)),
            (
                "coupling_rounds",
                J::count(totals.rounds.max(if steady { last.rounds } else { 0 })),
            ),
            ("times", J::Arr(self.saved)),
            ("max_c", J::Num(max)),
            ("max_at", object(hottest)),
            (
                "pads",
                named(thermal.pads.iter().map(|p| (&p.0, &p.1)).collect()),
            ),
            (
                "parts",
                named(thermal.parts.iter().map(|p| (&p.name, &p.cells)).collect()),
            ),
            ("currents", J::Arr(current.collect())),
            (
                "energy",
                if transient {
                    energy(&totals.energy, totals.joule, totals.error, "mj")
                } else {
                    J::Null
                },
            ),
            (
                "steady_power",
                if steady {
                    energy(&last.balance, last.joule, last.balance.error(), "mw")
                } else {
                    J::Null
                },
            ),
            ("images", J::Arr(self.images)),
        ]);
        Ok(ToolOutput {
            results,
            findings: Vec::new(),
            warnings,
        })
    }

    /// Data of the temperature overlay (R8).
    fn overlay(&self) -> J {
        let all = self.frames.iter().flat_map(|f| &f.temperature);
        let (lo, hi) = range(all.map(|t| f64::from(*t)));
        let parts = self.thermal.parts.iter().enumerate().map(|(k, p)| {
            let (a, b) = (p.area.min, p.area.max);
            J::obj([
                ("name", J::str(&p.name)),
                ("layer", J::count(p.layer)),
                ("box", J::Arr([a.0, a.1, b.0, b.1].map(J::Num).to_vec())),
                (
                    "t_c",
                    J::Arr(self.frames.iter().map(|f| J::Num(f.parts[k])).collect()),
                ),
            ])
        });
        let frames = self.frames.iter();
        J::obj([
            (
                "times",
                J::Arr(frames.clone().map(|f| J::opt_num(f.t_s)).collect()),
            ),
            ("min_c", J::Num(lo)),
            ("max_c", J::Num(hi)),
            (
                "t",
                J::Arr(
                    frames
                        .map(|f| {
                            J::Str(field::b64_f32(f.temperature.iter().map(|t| f64::from(*t))))
                        })
                        .collect(),
                ),
            ),
            ("parts", J::Arr(parts.collect())),
        ])
    }
}

/// PNG of the temperatures `t`, all copper layers one below the other. `scale`: colours from blue to
/// red; `None`: lowest to highest temperature.
pub(crate) fn image(g: &Grid, t: &[f64], scale: Option<(f64, f64)>) -> Vec<u8> {
    let nl = g.layers.len();
    let k = (1600 / g.nx.max(g.ny * nl)).clamp(1, 8);
    let (w, h) = (g.nx * k, g.ny * k * nl + GAP * (nl - 1));
    let (lo, hi) = scale.unwrap_or_else(|| range(t.iter().copied()));
    let mut rgb = vec![255u8; w * h * 3];
    for (c, t) in t.iter().enumerate() {
        let (l, ix, iy) = g.split(c);
        let px = if t.is_nan() {
            [200, 200, 200]
        } else {
            field::potential_colour(if hi > lo { (t - lo) / (hi - lo) } else { 0.5 })
        };
        let top = l * (g.ny * k + GAP) + iy * k;
        for y in top..top + k {
            let at = (y * w + ix * k) * 3;
            for p in rgb[at..at + 3 * k].chunks_exact_mut(3) {
                p.copy_from_slice(&px);
            }
        }
    }
    png::encode_rgb(w, h, &rgb)
}

fn object(pairs: Vec<(&'static str, J)>) -> J {
    J::Obj(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// Lowest and highest temperature of the board.
fn range(t: impl Iterator<Item = f64>) -> (f64, f64) {
    let known = t.filter(|t| !t.is_nan());
    known.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| {
        (lo.min(t), hi.max(t))
    })
}

/// A balance in thousandths: `mj` for J, `mw` for W.
fn energy(b: &super::Balance, joule: f64, error: f64, unit: &str) -> J {
    let values = [
        ("electrical", b.electrical),
        ("joule", joule),
        ("parts", b.parts),
        ("stored", b.stored),
        ("convection", b.convection),
        ("radiation", b.radiation),
        ("fixed", b.fixed),
    ];
    let values = values.map(|(k, v)| (format!("{k}_{unit}"), J::Num(v * 1e3)));
    let error = [("error_ppb".to_owned(), J::Num(error * 1e9))];
    J::Obj(values.into_iter().chain(error).collect())
}

/// Current field for the viewer; without a current all copper is unsolved.
fn current_field(t: &Thermal<'_>, s: &State) -> Result<(Solution, Field), LayoutError> {
    if let Some(current) = &s.current {
        let field = field::analyse(t.board, current, &t.cfg.field)?;
        return Ok((current.clone(), field));
    }
    Ok(no_current(t.board, &t.painted))
}

fn no_current(board: &Board, painted: &Painted) -> (Solution, Field) {
    let r = &painted.raster;
    let none = vec![f64::NAN; r.grid.cells()];
    let field = Field {
        ref_net: None,
        ref_voltage: 0.0,
        ref_from: "no current".to_owned(),
        layer_current: vec![false; r.grid.layers.len()],
        top: Vec::new(),
        vias: Vec::new(),
        necks: Vec::new(),
        necks_total: 0,
        warnings: Vec::new(),
    };
    let solution = Solution {
        voltage: none.clone(),
        loss: vec![0.0; none.len()],
        density: none.clone(),
        jx: none.clone(),
        jy: none,
        cell_net: r.net.clone(),
        nets: r.nets.clone(),
        cell_group: r.group.clone(),
        groups: painted.groups(&vec![0.0; painted.kinds.len()]),
        ports: Vec::new(),
        elements: Vec::new(),
        via_current: vec![0.0; board.vias.len()],
        pads: Vec::new(),
        copper_loss_w: 0.0,
        max_density: (0.0, String::new(), (0.0, 0.0)),
        port_power_w: 0.0,
        conservation_error: 0.0,
        iterations: 0,
        unknowns: 0,
        copper_cells: r.net.iter().filter(|n| **n != dc::raster::NONE).count(),
        warnings: Vec::new(),
        grid: r.grid.clone(),
    };
    (solution, field)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_times_start_at_zero_and_include_an_exact_multiple() {
        assert_eq!(times(1.0, 0.1), 11);
        assert_eq!(times(0.99, 0.1), 10);
        assert_eq!(times(0.0, 0.1), 1);
    }

    #[test]
    fn the_image_names_count_from_zero_up_to_the_limit() {
        assert_eq!(
            image_names(0.2, 0.1),
            ["thermal_0000.png", "thermal_0001.png", "thermal_0002.png"]
        );
        assert_eq!(image_names(1e9, 1.0).len(), MAX_IMAGES);
    }

    #[test]
    fn a_multiple_is_reached_despite_rounding_but_not_before() {
        // 3 * 0.1 is above 0.3 in binary.
        assert!(due(0.3, 3, 0.1));
        assert!(!due(0.299, 3, 0.1));
    }

    #[test]
    fn a_csv_field_with_a_comma_or_quote_is_quoted() {
        for (field, out) in [
            ("J1.1", "J1.1"),
            ("J1.1,2", "\"J1.1,2\""),
            ("a\"b", "\"a\"\"b\""),
            ("a\nb", "\"a\nb\""),
        ] {
            assert_eq!(quoted(field), out, "{field}");
        }
    }

    #[test]
    fn the_range_of_temperatures_leaves_out_cells_off_the_board() {
        let t = [f64::NAN, 30.0, 20.0, f64::NAN];
        assert_eq!(range(t.into_iter()), (20.0, 30.0));
    }
}
