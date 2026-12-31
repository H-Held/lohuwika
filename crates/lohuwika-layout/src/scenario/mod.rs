// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika layout scenario` (LoHuWiKa#039): a current enters a board at one pad and leaves it through
//! parallel fuses until they blow. Current and heat of the board (`thermal`, LoHuWiKa#037) and the
//! elements of the fuses (LoHuWiKa#038) are solved together in every time step. Format:
//! `docs/api/layout.md`.
//!
//! [`simulate`] runs, [`check`] judges the log, [`report`] writes the folder.

pub mod check;
pub mod config;
pub mod fuse;
pub mod report;

use std::path::Path;

use crate::board::{self, Board};
use crate::config::{self as layout_config, Config, DcElement, DcPlace, DcPort};
use crate::geom::dist;
use crate::sexpr::{self, Sx};
use crate::thermal::config::HeatSource;
use crate::thermal::model::pad_cells;
use crate::thermal::{time_text, State, Thermal};
use crate::{LayoutError, Outcome, EXIT_FINDINGS, EXIT_OK};

use config::Scenario;
use fuse::{Fuse, Fuses};
use lohuwika_libformat::part::fuse::FuseElement;

/// Most warming of a fuse element in one time step, K.
const STEP_K: f64 = 10.0;
/// A fuse blows when its element is at the melting temperature or at most this far above it, K.
const MELT_K: f64 = 0.5;
/// No step is shorter only because of [`STEP_K`], s.
const SHORTEST_S: f64 = 1e-6;
/// Most attempts to find the length of one step.
const ATTEMPTS: usize = 60;

/// State of all fuses at one time.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub t_s: f64,
    /// Per fuse: current in A, element and pads in °C.
    pub current_a: Vec<f64>,
    pub element_c: Vec<f64>,
    pub pads_c: Vec<f64>,
    /// Fuses that are open in this state.
    pub blown: Vec<bool>,
    /// Hottest place of the board, °C.
    pub max_c: f64,
    /// Part of the energy of the step that is missing.
    pub energy_error: f64,
}

/// A fuse that blew.
#[derive(Clone, Debug, PartialEq)]
pub struct Blow {
    /// Index of the fuse.
    pub fuse: usize,
    pub t_s: f64,
    pub current_a: f64,
    pub element_c: f64,
    pub pads_c: f64,
    pub board_max_c: f64,
}

/// Everything a run found.
#[derive(Clone, Debug, PartialEq)]
pub struct Log {
    pub names: Vec<String>,
    /// Distance of every fuse to the source, mm.
    pub distance_mm: Vec<f64>,
    pub source_a: f64,
    pub element: FuseElement,
    /// t = 0, every step, and after every blow a second row with the same time.
    pub rows: Vec<Row>,
    pub blows: Vec<Blow>,
    /// Temperature of the board at every blow and at the end, with the name of its image.
    pub maps: Vec<(String, Vec<f64>)>,
    pub grid: crate::dc::raster::Grid,
    pub warnings: Vec<String>,
    /// The run ended with this error.
    pub error: Option<LayoutError>,
}

/// Board, its file and the config of a scenario, ready for [`simulate`].
pub struct Input {
    pub board: Board,
    pub root: Sx,
    pub cfg: Config,
    pub element: FuseElement,
}

impl Input {
    pub fn read(s: &Scenario) -> Result<Self, LayoutError> {
        let (board, bytes) = board::read(&s.board)?;
        let root = sexpr::parse(&String::from_utf8_lossy(&bytes))
            .map_err(|e| LayoutError::input("E0701", e))?;
        let mut cfg = layout_config::load(Some(&s.config), &s.board)?;
        cfg.check_names(&board)?;
        if !(cfg.dc.sources.is_empty() && cfg.dc.elements.is_empty()) {
            let what = format!(
                "{} must have no [[dc_source]] and no [[dc_element]]: they come from the scenario",
                s.config.display()
            );
            return Err(LayoutError::input("E0903", what));
        }
        let element = report::part(s)?.element;
        for pad in s
            .refs
            .iter()
            .flat_map(|r| [format!("{r}.1"), format!("{r}.2")])
            .chain([s.pad.clone()])
        {
            if board.pad(&pad).is_none() {
                return Err(layout_config::unknown("pad", &pad));
            }
        }
        cfg.dc.sources.push(DcPort {
            name: "source".to_owned(),
            place: DcPlace::Pad(s.pad.clone()),
            current: Some(s.current_a),
            voltage: None,
            resistance: None,
            line: 0,
        });
        cfg.dc.elements = s
            .refs
            .iter()
            .map(|r| DcElement {
                name: r.clone(),
                pads: [format!("{r}.1"), format!("{r}.2")],
                resistance: element.r_cold,
                line: 0,
            })
            .collect();
        if s.contact_ohm > 0.0 {
            let reference = s.pad.split('.').next().unwrap_or_default().to_owned();
            cfg.thermal.heat_sources.push(HeatSource {
                reference,
                power_w: s.current_a * s.current_a * s.contact_ohm,
            });
        }
        Ok(Input {
            board,
            root,
            cfg,
            element,
        })
    }
}

/// Run until all fuses blew or the time is over. An error of the solver during the run is part of
/// the log; one before the first state is returned.
pub fn simulate(s: &Scenario, input: &Input) -> Result<Log, LayoutError> {
    let (board, cfg) = (&input.board, &input.cfg);
    let thermal = Thermal::new(board, &input.root, cfg)?;
    let set = &cfg.thermal;
    let start = thermal.model.start(set.start_c.unwrap_or(set.ambient_c));
    let list = s.refs.iter().map(|r| {
        let pads = ["1", "2"].map(|n| pad_cells(thermal.painted(), &format!("{r}.{n}")));
        let cells = pads.concat();
        Fuse {
            name: r.clone(),
            before: fuse::mean(&start, &cells),
            after: 0.0,
            cells,
            blown: false,
        }
    });
    let mut fuses = Fuses {
        dc: cfg.dc.clone(),
        element: input.element,
        list: list.collect(),
        ambient: (!s.ambient_from_board).then_some(set.ambient_c),
        dt: 0.0,
    };
    for f in &mut fuses.list {
        f.before = fuses.ambient.unwrap_or(f.before);
        f.after = f.before;
    }
    fuses.reset();
    let place = |pad: &str| board.pad(pad).map_or((0.0, 0.0), |p| p.1.pos);
    let far = |r: &String| {
        let (a, b) = (place(&format!("{r}.1")), place(&format!("{r}.2")));
        dist(place(&s.pad), ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0))
    };
    let mut state = State {
        t_s: Some(0.0),
        current: thermal.current(&fuses.dc, &start, None)?,
        temperature: start,
        balance: Default::default(),
        joule: 0.0,
        rounds: 0,
    };
    let mut log = Log {
        names: s.refs.clone(),
        distance_mm: s.refs.iter().map(far).collect(),
        source_a: s.current_a,
        element: input.element,
        rows: vec![row(&fuses, &state)],
        blows: Vec::new(),
        maps: Vec::new(),
        grid: thermal.grid().clone(),
        warnings: thermal.warnings.clone(),
        error: None,
    };
    let mut dt = set.dt.min(input.element.r_th * input.element.c_th / 10.0);
    let mut t = 0.0;
    // An element can be too hot before any current flows (LoHuWiKa#397).
    if let Err(e) = blow(&thermal, &mut fuses, &mut state, &mut log, t) {
        log.error = Some(e);
    }
    while log.error.is_none() && t < s.t_end && fuses.list.iter().any(|f| !f.blown) {
        // No rest that is only rounding.
        let left = s.t_end - t;
        let step = if left < dt * 1.000_001 { left } else { dt };
        let (new, used) = match advance(&thermal, &mut fuses, &state, t, step) {
            Ok(done) => done,
            Err(e) => {
                log.error = Some(e);
                break;
            }
        };
        t = if used == left { s.t_end } else { t + used };
        let warmest = fuses.list.iter().filter(|f| !f.blown);
        let warmest = warmest.map(|f| (f.after - f.before).abs());
        let warmest = warmest.fold(1e-9, f64::max);
        dt = (used * (0.8 * STEP_K / warmest).min(2.0)).min(set.dt);
        state = new;
        state.t_s = Some(t);
        log.rows.push(row(&fuses, &state));
        if let Err(e) = blow(&thermal, &mut fuses, &mut state, &mut log, t) {
            log.error = Some(e);
        }
    }
    log.maps.push(("end.png".to_owned(), state.temperature));
    Ok(log)
}

/// End of a step at `t`: every element at the melting temperature opens, the nearest to the source
/// first, and the current moves to the fuses that are left.
fn blow(
    thermal: &Thermal<'_>,
    fuses: &mut Fuses,
    state: &mut State,
    log: &mut Log,
    t: f64,
) -> Result<(), LayoutError> {
    let melted = |f: &Fuse| !f.blown && f.after >= fuses.element.t_melt;
    let mut now: Vec<usize> = (0..fuses.list.len())
        .filter(|k| melted(&fuses.list[*k]))
        .collect();
    now.sort_by(|a, b| log.distance_mm[*a].total_cmp(&log.distance_mm[*b]));
    let last = log.rows.last().expect("the state at `t`").clone();
    for k in &now {
        log.blows.push(Blow {
            fuse: *k,
            t_s: t,
            current_a: last.current_a[*k],
            element_c: last.element_c[*k],
            pads_c: last.pads_c[*k],
            board_max_c: last.max_c,
        });
        fuses.list[*k].blown = true;
        let name = format!("blow_{:02}_{}.png", log.blows.len(), log.names[*k]);
        log.maps.push((name, state.temperature.clone()));
    }
    fuses.accept();
    if !now.is_empty() && fuses.list.iter().any(|f| !f.blown) {
        // The current moves at once, the temperatures stay.
        state.current = thermal.current(&fuses.dc, &state.temperature, None)?;
        state.balance = Default::default();
        log.rows.push(row(fuses, state));
    }
    Ok(())
}

/// One time step from `state` at `t`, at most `dt` long: shorter when an element warms up too much, and
/// so that it ends when the first fuse melts. Returns the new state and the length.
fn advance(
    thermal: &Thermal<'_>,
    fuses: &mut Fuses,
    state: &State,
    t: f64,
    mut dt: f64,
) -> Result<(State, f64), LayoutError> {
    let melt = fuses.element.t_melt;
    let volts = state.current.as_ref().map(|c| &c.voltage[..]);
    for _ in 0..ATTEMPTS {
        fuses.dt = dt;
        fuses.reset();
        let from = &state.temperature;
        let step = Some((&from[..], dt));
        let new = match thermal.couple(fuses, step, from.clone(), volts, Some(t + dt)) {
            // Too long for the rounds of current and temperature.
            Err(e) if e.code == "E0910" && dt > SHORTEST_S => {
                dt /= 4.0;
                continue;
            }
            new => new?,
        };
        let intact = || fuses.list.iter().filter(|f| !f.blown);
        let warmest = intact().map(|f| (f.after - f.before).abs());
        let warmest = warmest.fold(0.0, f64::max);
        if warmest > STEP_K && dt > SHORTEST_S {
            dt *= (0.8 * STEP_K / warmest).max(0.05);
            continue;
        }
        // An element that starts above it leaves no time to find: `part` would not be positive.
        let over = intact().filter(|f| f.before < melt && f.after > melt + MELT_K);
        let part = over.map(|f| (melt + MELT_K / 2.0 - f.before) / (f.after - f.before));
        let part = part.fold(1.0, f64::min);
        if part < 1.0 {
            dt *= part;
            continue;
        }
        return Ok((new, dt));
    }
    let when = time_text(t);
    let what = format!("no time step fits the fuses at t = {when} s");
    Err(LayoutError::input("E0910", what))
}

fn row(fuses: &Fuses, state: &State) -> Row {
    let elements = state.current.iter().flat_map(|c| &c.elements);
    let list = || fuses.list.iter();
    Row {
        t_s: state.t_s.unwrap_or(0.0),
        current_a: elements.map(|e| e.current_a).collect(),
        element_c: list().map(|f| f.after).collect(),
        pads_c: list()
            .map(|f| fuse::mean(&state.temperature, &f.cells))
            .collect(),
        blown: list().map(|f| f.blown).collect(),
        max_c: state.hottest().0,
        energy_error: state.balance.error(),
    }
}

/// Run the scenario file `path` and write its report into `out`; `None`: `<name>-report` next to it.
/// Exit code [`EXIT_FINDINGS`] when a check fails.
pub fn run(path: &Path, out: Option<&Path>) -> Result<Outcome, LayoutError> {
    let s = Scenario::read(path)?;
    let input = Input::read(&s)?;
    let log = simulate(&s, &input)?;
    let checks = check::all(&s, &log);
    let folder = path.with_file_name(format!("{}-report", s.name));
    let folder = out.unwrap_or(&folder);
    let stdout = report::write(&s, &input, &log, &checks, folder)?;
    if let Some(e) = log.error {
        return Err(e);
    }
    Ok(Outcome {
        stdout,
        warnings: log.warnings,
        exit: if check::passed(&checks) {
            EXIT_OK
        } else {
            EXIT_FINDINGS
        },
    })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    /// LoHuWiKa#397 C4: an element above the melting temperature gives no step of 0 or below.
    #[test]
    fn t397_c4_a_hot_element_gives_a_positive_step() {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/fuse-cascade/edge.toml"
        );
        let s = Scenario::read(Path::new(file)).expect("scenario");
        let mut input = Input::read(&s).expect("input");
        input.cfg.dc.grid_mm = 4.0;
        let thermal = Thermal::new(&input.board, &input.root, &input.cfg).expect("model");
        let cold = thermal.model.start(25.0);
        for (start, amps) in [(420.0, 300.0), (450.0, 300.0), (450.0, 1e-3), (25.0, 1e3)] {
            let mut dc = input.cfg.dc.clone();
            dc.sources[0].current = Some(amps);
            let fuse = |name: &String| Fuse {
                name: name.clone(),
                cells: pad_cells(thermal.painted(), &format!("{name}.1")),
                before: start,
                after: start,
                blown: false,
            };
            let mut fuses = Fuses {
                dc,
                element: input.element,
                list: s.refs.iter().map(fuse).collect(),
                ambient: Some(start),
                dt: 0.0,
            };
            fuses.reset();
            let state = State {
                t_s: Some(0.0),
                current: thermal.current(&fuses.dc, &cold, None).expect("current"),
                temperature: cold.clone(),
                balance: Default::default(),
                joule: 0.0,
                rounds: 0,
            };
            let step = advance(&thermal, &mut fuses, &state, 0.0, 1e-2).map(|(_, dt)| dt);
            assert!(
                step.as_ref().is_ok_and(|dt| *dt > 0.0 && *dt <= 1e-2),
                "{start} °C, {amps} A: {step:?}"
            );
        }
    }
}
