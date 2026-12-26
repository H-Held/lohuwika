// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Polling event source (LoHuWiKa#026 R7): every [`INTERVAL`] a [`Snapshot`] of the PCB
//! (selection and items); the difference to the last one gives the events. The first
//! snapshot of a board is the baseline and gives no event. `by` is always `unknown`.

use super::event::{self, BY_UNKNOWN};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Poll interval.
pub const INTERVAL: Duration = Duration::from_millis(200);
/// Text of the event source in `get_status` and `activity_subscribe`.
pub const SOURCE: &str = "polling (PCB only)";
/// End of the stream when KiCad goes away.
pub const KICAD_CLOSED: &str = "KiCad closed; event stream ended";

/// The KiCad project of the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// Folder of the project (`ProjectSpecifier.path`).
    pub dir: PathBuf,
    /// Name without `.kicad_pro`.
    pub name: String,
}

/// State of one board item that matters for events.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Short type name: `footprint`, `track`, `arc`, `via`.
    pub kind: &'static str,
    /// Reference of a footprint.
    pub reference: Option<String>,
    /// Position in nm (footprint, via).
    pub pos: Option<(i64, i64)>,
    /// Orientation in degrees (footprint).
    pub rot: Option<f64>,
    /// Net name (track, arc, via).
    pub net: Option<String>,
    /// Other compared properties by name, as text.
    pub props: BTreeMap<&'static str, String>,
}

/// One selected item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    /// UUID.
    pub uuid: String,
    /// Short type name (`footprint`, `pad`, `track`, ...).
    pub kind: String,
    /// Reference of a footprint.
    pub reference: Option<String>,
}

/// What one poll saw.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    /// Board file, for example `demo.kicad_pcb`; another file is a new baseline.
    pub board: String,
    /// Project of the board, if KiCad names one.
    pub project: Option<Project>,
    /// Items by UUID.
    pub items: BTreeMap<String, Item>,
    /// Selection in KiCad's order.
    pub selection: Vec<Selected>,
}

/// Why a poll gave no snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PollError {
    /// KiCad is busy (for example during a drag): try again at the next tick.
    Busy,
    /// KiCad runs, but no board is open.
    NoBoard,
    /// KiCad is not running or closed the connection.
    Gone,
    /// Anything else; the text is logged once.
    Other(String),
}

/// Where snapshots come from.
pub trait Source: Send {
    /// Take one snapshot.
    ///
    /// # Errors
    /// [`PollError`].
    fn snapshot(&mut self) -> Result<Snapshot, PollError>;
}

/// Where the poller sends its results.
pub trait Sink: Send + Sync {
    /// New events (may be empty) of the board of `snap`.
    fn events(&self, snap: &Snapshot, events: Vec<Value>);
    /// KiCad went away after it was seen.
    fn ended(&self);
    /// A problem, once per distinct text.
    fn warn(&self, text: &str);
}

fn base(t: &str, kind: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("t".into(), t.into());
    m.insert("editor".into(), "pcb".into());
    m.insert("kind".into(), kind.into());
    m.insert("by".into(), BY_UNKNOWN.into());
    m
}

/// `ref`/`refs`, `uuid`/`uuids` and `item` of a list of `(uuid, kind, reference)`; items
/// with a reference come first, so `refs[i]` belongs to `uuids[i]`.
fn name(m: &mut Map<String, Value>, list: &[(&str, &str, Option<&str>)]) {
    let mut list = list.to_vec();
    list.sort_by_key(|(_, _, r)| r.is_none());
    let refs: Vec<&str> = list.iter().filter_map(|(_, _, r)| *r).collect();
    let uuids: Vec<&str> = list.iter().map(|(u, _, _)| *u).collect();
    let unnamed: Vec<&str> = list
        .iter()
        .filter(|(_, _, r)| r.is_none())
        .map(|(_, k, _)| *k)
        .collect();
    if let [u] = uuids.as_slice() {
        m.insert("uuid".into(), (*u).into());
        if let [r] = refs.as_slice() {
            m.insert("ref".into(), (*r).into());
        }
    } else {
        m.insert("uuids".into(), json!(uuids));
        if !refs.is_empty() {
            m.insert("refs".into(), json!(refs));
        }
    }
    let kind = match list.first() {
        Some((_, k, _)) if list.iter().all(|(_, x, _)| x == k) => *k,
        _ if !unnamed.is_empty() && unnamed.iter().all(|k| *k == unnamed[0]) => unnamed[0],
        _ => "item",
    };
    m.insert("item".into(), kind.into());
}

fn selection_event(t: &str, kind: &str, items: &[&Selected]) -> Value {
    let mut m = base(t, kind);
    let list: Vec<(&str, &str, Option<&str>)> = items
        .iter()
        .map(|s| (s.uuid.as_str(), s.kind.as_str(), s.reference.as_deref()))
        .collect();
    name(&mut m, &list);
    Value::Object(m)
}

fn item_event(t: &str, kind: &str, uuid: &str, it: &Item) -> Map<String, Value> {
    let mut m = base(t, kind);
    name(&mut m, &[(uuid, it.kind, it.reference.as_deref())]);
    if let Some(n) = &it.net {
        m.insert("net".into(), n.clone().into());
    }
    m
}

/// Events from `old` to `new` at time `t`: selection first (`deselect`, `select`), then
/// items in UUID order (`delete`, `add`, `move`, `modify`).
#[must_use]
pub fn diff(old: &Snapshot, new: &Snapshot, t: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let has = |s: &Snapshot, u: &str| s.selection.iter().any(|x| x.uuid == u);
    let gone: Vec<&Selected> = old
        .selection
        .iter()
        .filter(|s| !has(new, &s.uuid))
        .collect();
    let came: Vec<&Selected> = new
        .selection
        .iter()
        .filter(|s| !has(old, &s.uuid))
        .collect();
    if !gone.is_empty() {
        out.push(selection_event(t, "deselect", &gone));
    }
    if !came.is_empty() {
        out.push(selection_event(t, "select", &came));
    }
    for (u, it) in &old.items {
        if !new.items.contains_key(u) {
            let mut m = item_event(t, "delete", u, it);
            if let Some(p) = it.pos {
                m.insert("from".into(), event::point(p));
            }
            out.push(Value::Object(m));
        }
    }
    for (u, it) in &new.items {
        let Some(was) = old.items.get(u) else {
            let mut m = item_event(t, "add", u, it);
            if let Some(p) = it.pos {
                m.insert("to".into(), event::point(p));
            }
            out.push(Value::Object(m));
            continue;
        };
        if was.pos != it.pos || was.rot != it.rot {
            let mut m = item_event(t, "move", u, it);
            if let (Some(a), Some(b)) = (was.pos, it.pos) {
                m.insert("from".into(), event::point(a));
                m.insert("to".into(), event::point(b));
            }
            if let (Some(a), Some(b)) = (was.rot, it.rot) {
                if a != b {
                    m.insert("rot".into(), json!([a, b]));
                }
            }
            out.push(Value::Object(m));
        }
        let mut changed: Vec<&str> = it
            .props
            .iter()
            .filter(|(k, v)| was.props.get(*k) != Some(*v))
            .map(|(k, _)| *k)
            .chain(
                was.props
                    .keys()
                    .filter(|k| !it.props.contains_key(*k))
                    .copied(),
            )
            .collect();
        if was.reference != it.reference {
            changed.insert(0, "reference");
        }
        if was.net != it.net {
            changed.push("net");
        }
        if !changed.is_empty() {
            let mut m = item_event(t, "modify", u, it);
            m.insert("changed".into(), json!(changed));
            out.push(Value::Object(m));
        }
    }
    out
}

/// Poll until `stop` is set. Busy KiCad: tick skipped. No board: no baseline until one
/// opens. KiCad gone after it was seen: [`Sink::ended`] once.
pub fn run(source: &mut dyn Source, sink: &dyn Sink, stop: &AtomicBool, interval: Duration) {
    let mut last: Option<Snapshot> = None;
    let mut seen = false;
    let mut warned: Option<String> = None;
    while !stop.load(Ordering::SeqCst) {
        let start = Instant::now();
        match source.snapshot() {
            Ok(s) => {
                seen = true;
                warned = None;
                let t = lohuwika_trace::time::format_utc_ms(lohuwika_trace::time::now_ms());
                let events = match &last {
                    Some(old) if old.board == s.board => diff(old, &s, &t),
                    _ => Vec::new(),
                };
                sink.events(&s, events);
                last = Some(s);
            }
            Err(PollError::Busy) => {}
            Err(PollError::NoBoard) => last = None,
            Err(PollError::Gone) => {
                if seen {
                    sink.ended();
                }
                seen = false;
                last = None;
            }
            Err(PollError::Other(text)) => {
                if warned.as_deref() != Some(&text) {
                    sink.warn(&text);
                    warned = Some(text);
                }
            }
        }
        if let Some(rest) = interval.checked_sub(start.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    const T: &str = "2026-12-26T14:03:11.204Z";

    fn fp(r: &str, x: i64, y: i64) -> Item {
        Item {
            kind: "footprint",
            reference: Some(r.into()),
            pos: Some((x, y)),
            rot: Some(0.0),
            net: None,
            props: BTreeMap::from([("layer", "F.Cu".to_owned()), ("value", "10k".to_owned())]),
        }
    }

    fn snap(items: &[(&str, Item)], sel: &[(&str, &str, Option<&str>)]) -> Snapshot {
        Snapshot {
            board: "demo.kicad_pcb".into(),
            project: None,
            items: items
                .iter()
                .map(|(u, i)| ((*u).to_owned(), i.clone()))
                .collect(),
            selection: sel
                .iter()
                .map(|(u, k, r)| Selected {
                    uuid: (*u).into(),
                    kind: (*k).into(),
                    reference: r.map(str::to_owned),
                })
                .collect(),
        }
    }

    #[test]
    fn select_then_move() {
        let a = snap(&[("u5", fp("R5", 102_100_000, 55_000_000))], &[]);
        let b = snap(
            &[("u5", fp("R5", 102_100_000, 55_000_000))],
            &[("u5", "footprint", Some("R5"))],
        );
        let c = snap(
            &[("u5", fp("R5", 104_200_000, 55_000_000))],
            &[("u5", "footprint", Some("R5"))],
        );
        assert_eq!(
            diff(&a, &b, T),
            vec![
                json!({"t": T, "editor": "pcb", "kind": "select", "ref": "R5", "uuid": "u5",
                        "item": "footprint", "by": "unknown"})
            ]
        );
        assert_eq!(
            diff(&b, &c, T),
            vec![
                json!({"t": T, "editor": "pcb", "kind": "move", "ref": "R5", "uuid": "u5",
                        "item": "footprint", "from": [102.1, 55.0], "to": [104.2, 55.0],
                        "by": "unknown"})
            ]
        );
        assert_eq!(
            super::super::event::line(&diff(&b, &c, T)[0]),
            "14:03:11.204 pcb unknown move R5 (102.1, 55.0) -> (104.2, 55.0)"
        );
    }

    #[test]
    fn unchanged_board_gives_no_event() {
        // Pan and zoom change neither items nor selection (C4).
        let a = snap(
            &[("u5", fp("R5", 1, 2))],
            &[("u5", "footprint", Some("R5"))],
        );
        assert!(diff(&a, &a.clone(), T).is_empty());
    }

    #[test]
    fn add_delete_modify_rotate_and_deselect() {
        let mut r6 = fp("R6", 0, 0);
        let track = Item {
            kind: "track",
            reference: None,
            pos: None,
            rot: None,
            net: Some("GND".into()),
            props: BTreeMap::from([("width", "250000".to_owned())]),
        };
        let a = snap(
            &[("u6", r6.clone()), ("u7", fp("R7", 5_000_000, 0))],
            &[("u6", "footprint", Some("R6")), ("t1", "pad", None)],
        );
        r6.rot = Some(90.0);
        r6.props.insert("value", "22k".into());
        let b = snap(&[("t1", track), ("u6", r6)], &[]);
        let e = diff(&a, &b, T);
        let kinds: Vec<&str> = e.iter().map(|v| v["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["deselect", "delete", "add", "move", "modify"]);
        assert_eq!(e[0]["refs"], json!(["R6"]));
        assert_eq!(e[0]["uuids"], json!(["u6", "t1"]));
        assert_eq!(e[0]["item"], "pad", "type of the items without reference");
        assert_eq!(e[1]["ref"], "R7");
        assert_eq!(e[1]["from"], json!([5.0, 0.0]));
        assert_eq!(e[2]["item"], "track");
        assert_eq!(e[2]["net"], "GND");
        assert!(e[2].get("ref").is_none());
        assert_eq!(e[3]["rot"], json!([0.0, 90.0]));
        assert_eq!(e[3]["from"], e[3]["to"]);
        assert_eq!(e[4]["changed"], json!(["value"]));
    }

    struct Script(Vec<Result<Snapshot, PollError>>);
    impl Source for Script {
        fn snapshot(&mut self) -> Result<Snapshot, PollError> {
            if self.0.is_empty() {
                Err(PollError::Gone)
            } else {
                self.0.remove(0)
            }
        }
    }

    #[derive(Default)]
    struct Rec(Mutex<Vec<String>>, Arc<AtomicBool>);
    impl Sink for Rec {
        fn events(&self, _: &Snapshot, events: Vec<Value>) {
            for e in events {
                self.0
                    .lock()
                    .unwrap()
                    .push(e["kind"].as_str().unwrap().into());
            }
        }
        fn ended(&self) {
            self.0.lock().unwrap().push("end".into());
            self.1.store(true, Ordering::SeqCst);
        }
        fn warn(&self, t: &str) {
            self.0.lock().unwrap().push(format!("warn {t}"));
        }
    }

    #[test]
    fn loop_baseline_busy_board_switch_and_end() {
        let s0 = snap(&[("u", fp("R1", 0, 0))], &[]);
        let s1 = snap(&[("u", fp("R1", 1, 0))], &[]);
        let mut other = s1.clone();
        other.board = "other.kicad_pcb".into();
        let mut src = Script(vec![
            Err(PollError::Gone), // not seen yet: no end
            Ok(s0.clone()),       // baseline
            Err(PollError::Busy),
            Err(PollError::Other("x".into())),
            Err(PollError::Other("x".into())), // warned once
            Ok(s1.clone()),                    // move
            Ok(other),                         // new board: baseline
            Err(PollError::NoBoard),
            Ok(s0), // baseline again
            Ok(s1), // move
        ]);
        let rec = Rec::default();
        let stop = Arc::clone(&rec.1);
        run(&mut src, &rec, &stop, Duration::from_millis(1));
        assert_eq!(
            *rec.0.lock().unwrap(),
            vec!["warn x", "move", "move", "end"]
        );
    }
}
