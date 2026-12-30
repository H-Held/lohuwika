// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! [`Source`] for KiCad 10 over the IPC API (LoHuWiKa#026 R7): `GetOpenDocuments` (PCB),
//! `GetItems` (footprints, tracks, arcs, vias) and `GetSelection` per poll. Read requests
//! only. Messages of KiCad 10.0.8 (`common/commands/editor_commands.proto`,
//! `board/board_types.proto`), own decoding.
//!
//! **KiCad 10 hangs at its end** when a request arrives after its event loop has stopped: the
//! API thread waits for the answer for ever and the process stays (seen with 10.0.8, same code
//! in 10.0.9). Before that KiCad removes the lock file of the board (`~<board>.lck`). So every
//! request needs that file; without it nothing is sent until the board is back or
//! [`QUIET`] is over, and a bare connect tells whether KiCad still runs.

use super::poll::{Item, PollError, Project, Selected, Snapshot, Source};
use crate::checks;
use crate::kicad::{KicadClient, KicadError};
use crate::proto::{self, Field, ProtoError, Writer};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// `DocumentType.DOCTYPE_PCB`.
pub const DOCTYPE_PCB: u64 = 3;
/// `KiCadObjectType` values polled: footprint, track, via, arc.
pub const POLLED_TYPES: [u64; 4] = [1, 11, 12, 13];
/// Time limit of one poll request: a hanging KiCad must not stop the poller for 30 s.
pub const POLL_TIMEOUT: Duration = Duration::from_secs(5);
/// `GetOpenDocuments` again after this many polls (the board can change).
pub const DOCUMENT_EVERY: u32 = 5;
/// No request for this long after a board is gone: KiCad may be quitting (0.7 to 3.3 s seen).
pub const QUIET: Duration = Duration::from_secs(10);

const AS_NOT_READY: u64 = 4;
const AS_UNHANDLED: u64 = 5;
const AS_BUSY: u64 = 7;
const IRS_OK: u64 = 1;

type Fields<'a> = Vec<(u32, Field<'a>)>;

fn msg<'a>(f: &Fields<'a>, n: u32) -> Result<Fields<'a>, ProtoError> {
    proto::fields(proto::get_bytes(f, n)?.unwrap_or_default())
}

fn all<'a>(f: &Fields<'a>, n: u32) -> Result<Vec<&'a [u8]>, ProtoError> {
    f.iter()
        .filter(|(k, _)| *k == n)
        .map(|(_, v)| match v {
            Field::Bytes(b) => Ok(*b),
            _ => Err(ProtoError(format!("field {n} has the wrong wire type"))),
        })
        .collect()
}

/// `int64` as written on the wire (two's complement in a varint).
fn int64(f: &Fields<'_>, n: u32) -> Result<i64, ProtoError> {
    Ok(proto::get_uint(f, n)? as i64)
}

fn double(f: &Fields<'_>, n: u32) -> Result<f64, ProtoError> {
    let mut v = 0.0;
    for (k, x) in f {
        if *k == n {
            match x {
                Field::Fixed64(b) => v = f64::from_bits(*b),
                _ => return Err(ProtoError(format!("field {n} has the wrong wire type"))),
            }
        }
    }
    Ok(v)
}

fn vector(f: &Fields<'_>, n: u32) -> Result<(i64, i64), ProtoError> {
    let v = msg(f, n)?;
    Ok((int64(&v, 1)?, int64(&v, 2)?))
}

fn kiid(f: &Fields<'_>) -> Result<String, ProtoError> {
    proto::get_string(&msg(f, 1)?, 1)
}

/// Text of a board `Field` (`text.text.text`).
fn field_text(f: &Fields<'_>, n: u32) -> Result<String, ProtoError> {
    proto::get_string(&msg(&msg(&msg(f, n)?, 3)?, 2)?, 5)
}

fn net(f: &Fields<'_>, n: u32) -> Result<String, ProtoError> {
    proto::get_string(&msg(f, n)?, 2)
}

/// Short type name of a full protobuf item type.
#[must_use]
pub fn kind_name(type_name: &str) -> &'static str {
    match type_name {
        "kiapi.board.types.FootprintInstance" => "footprint",
        "kiapi.board.types.Track" => "track",
        "kiapi.board.types.Arc" => "arc",
        "kiapi.board.types.Via" => "via",
        "kiapi.board.types.Pad" => "pad",
        "kiapi.board.types.BoardGraphicShape" => "shape",
        "kiapi.board.types.BoardText" => "text",
        "kiapi.board.types.BoardTextBox" => "text box",
        "kiapi.board.types.Field" => "field",
        "kiapi.board.types.Zone" => "zone",
        "kiapi.board.types.Dimension" => "dimension",
        "kiapi.board.types.Group" => "group",
        _ => "item",
    }
}

/// `google.protobuf.Any` → (type name, value).
fn any(data: &[u8]) -> Result<(String, &[u8]), ProtoError> {
    let f = proto::fields(data)?;
    let url = proto::get_string(&f, 1)?;
    let name = url.rsplit_once('/').map_or(url.as_str(), |(_, n)| n);
    Ok((
        name.to_owned(),
        proto::get_bytes(&f, 2)?.unwrap_or_default(),
    ))
}

/// Decode one polled item; `None` for other types.
///
/// # Errors
/// [`ProtoError`].
pub fn decode_item(data: &[u8]) -> Result<Option<(String, Item)>, ProtoError> {
    let (ty, value) = any(data)?;
    let f = proto::fields(value)?;
    let uuid = kiid(&f)?;
    let text = |n: u32| -> Result<String, ProtoError> { Ok(proto::get_uint(&f, n)?.to_string()) };
    let p = |n: u32| -> Result<String, ProtoError> {
        let (x, y) = vector(&f, n)?;
        Ok(format!("{x},{y}"))
    };
    let dist = |n: u32| -> Result<String, ProtoError> { Ok(int64(&msg(&f, n)?, 1)?.to_string()) };
    let item = match kind_name(&ty) {
        "footprint" => Item {
            kind: "footprint",
            reference: Some(field_text(&f, 7)?),
            pos: Some(vector(&f, 2)?),
            rot: Some(double(&msg(&f, 3)?, 1)?),
            net: None,
            props: BTreeMap::from([
                ("layer", text(4)?),
                ("locked", text(5)?),
                ("value", field_text(&f, 8)?),
            ]),
        },
        "track" => Item {
            kind: "track",
            reference: None,
            pos: None,
            rot: None,
            net: Some(net(&f, 7)?),
            props: BTreeMap::from([
                ("start", p(2)?),
                ("end", p(3)?),
                ("width", dist(4)?),
                ("locked", text(5)?),
                ("layer", text(6)?),
            ]),
        },
        "arc" => Item {
            kind: "arc",
            reference: None,
            pos: None,
            rot: None,
            net: Some(net(&f, 8)?),
            props: BTreeMap::from([
                ("start", p(2)?),
                ("mid", p(3)?),
                ("end", p(4)?),
                ("width", dist(5)?),
                ("locked", text(6)?),
                ("layer", text(7)?),
            ]),
        },
        "via" => {
            let stack: String = proto::get_bytes(&f, 3)?
                .unwrap_or_default()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            Item {
                kind: "via",
                reference: None,
                pos: Some(vector(&f, 2)?),
                rot: None,
                net: Some(net(&f, 5)?),
                props: BTreeMap::from([("pad_stack", stack), ("locked", text(4)?)]),
            }
        }
        _ => return Ok(None),
    };
    Ok(Some((uuid, item)))
}

/// Decode one selected item (any type).
///
/// # Errors
/// [`ProtoError`].
pub fn decode_selected(data: &[u8]) -> Result<Selected, ProtoError> {
    let (ty, value) = any(data)?;
    let f = proto::fields(value)?;
    let kind = kind_name(&ty);
    Ok(Selected {
        uuid: kiid(&f)?,
        kind: kind.to_owned(),
        reference: if kind == "footprint" {
            Some(field_text(&f, 7)?)
        } else {
            None
        },
    })
}

/// `GetOpenDocuments { type: DOCTYPE_PCB }`.
#[must_use]
pub fn open_documents_request() -> Vec<u8> {
    let mut w = Writer::new();
    w.uint(1, DOCTYPE_PCB);
    w.into_bytes()
}

fn header(document: &[u8]) -> Writer {
    let mut h = Writer::new();
    h.bytes(1, document);
    h
}

/// `GetItems { header { document }, types: [footprint, track, via, arc] }` (packed).
#[must_use]
pub fn items_request(document: &[u8]) -> Vec<u8> {
    // Packed repeated enum; every value is below 128, so one byte each.
    let packed: Vec<u8> = POLLED_TYPES.iter().map(|t| *t as u8).collect();
    let mut w = Writer::new();
    w.message(1, &header(document));
    w.bytes(2, &packed);
    w.into_bytes()
}

/// `GetSelection { header { document } }`: every selected item.
#[must_use]
pub fn selection_request(document: &[u8]) -> Vec<u8> {
    let mut w = Writer::new();
    w.message(1, &header(document));
    w.into_bytes()
}

/// The open board: `DocumentSpecifier` as sent, board file, project.
pub type OpenBoard = (Vec<u8>, String, Option<Project>);

/// The open board from a `GetOpenDocumentsResponse`: (`DocumentSpecifier`, file, project).
///
/// # Errors
/// [`ProtoError`].
pub fn decode_board(data: &[u8]) -> Result<Option<OpenBoard>, ProtoError> {
    let f = proto::fields(data)?;
    for d in all(&f, 1)? {
        let m = proto::fields(d)?;
        let file = proto::get_string(&m, 4)?;
        if proto::get_uint(&m, 1)? != DOCTYPE_PCB || file.is_empty() {
            continue;
        }
        let p = msg(&m, 5)?;
        let (name, dir) = (proto::get_string(&p, 1)?, proto::get_string(&p, 2)?);
        let project = (!dir.is_empty()).then(|| Project {
            dir: PathBuf::from(dir),
            name: if name.is_empty() {
                file.trim_end_matches(".kicad_pcb").to_owned()
            } else {
                name
            },
        });
        return Ok(Some((d.to_vec(), file, project)));
    }
    Ok(None)
}

fn poll_error(e: KicadError) -> PollError {
    match e {
        KicadError::NotRunning | KicadError::Closed => PollError::Gone,
        KicadError::Status {
            code: AS_BUSY | AS_NOT_READY,
            ..
        } => PollError::Busy,
        KicadError::Status {
            code: AS_UNHANDLED, ..
        } => PollError::NoBoard,
        e => PollError::Other(format!("activity polling: {e}")),
    }
}

fn bad(e: ProtoError) -> PollError {
    PollError::Other(format!(
        "activity polling: unexpected answer from KiCad: {e}"
    ))
}

/// KiCad's lock file of a board or project file.
#[must_use]
pub fn lock_file(file: &Path) -> PathBuf {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    file.with_file_name(format!("~{name}.lck"))
}

/// No board is open: when to ask KiCad again.
struct Wait {
    /// Lock file of the board that may come (back): ask at once when it exists.
    board: Option<PathBuf>,
    /// Lock file of the project: while it exists, only its board can come.
    project: Option<PathBuf>,
    /// Else not before this time.
    next: Instant,
}

/// Polls one KiCad.
pub struct KicadPcb {
    kicad: KicadClient,
    board: Option<OpenBoard>,
    /// Lock file of the open board, once it was seen.
    lock: Option<PathBuf>,
    wait: Option<Wait>,
    polls: u32,
    /// [`QUIET`]; shorter in tests.
    pub quiet: Duration,
}

impl KicadPcb {
    /// Poll through `kicad` (time limit [`POLL_TIMEOUT`]).
    #[must_use]
    pub fn new(mut kicad: KicadClient) -> Self {
        kicad.timeout = kicad.timeout.min(POLL_TIMEOUT);
        Self {
            kicad,
            board: None,
            lock: None,
            wait: None,
            polls: 0,
            quiet: QUIET,
        }
    }

    /// The board is gone. `project`: the open project, as far as known.
    fn no_board(&mut self, project: Option<&Project>) -> PollError {
        let of = |ext: &str| project.map(|p| lock_file(&p.dir.join(format!("{}.{ext}", p.name))));
        self.wait = Some(Wait {
            board: self.lock.take().or_else(|| of("kicad_pcb")),
            project: of("kicad_pro"),
            next: Instant::now() + self.quiet,
        });
        self.board = None;
        PollError::NoBoard
    }

    /// `Ok`: KiCad may be asked. No request is sent here.
    fn may_ask(&mut self) -> Result<(), PollError> {
        let Some(w) = &mut self.wait else {
            return Ok(());
        };
        let exists = |p: &Option<PathBuf>| p.as_ref().is_some_and(|p| p.exists());
        if !exists(&w.board) {
            if !self.kicad.listening() {
                self.wait = None;
                return Err(PollError::Gone);
            }
            if exists(&w.project) {
                w.next = Instant::now() + self.quiet;
            }
            if Instant::now() < w.next {
                return Err(PollError::NoBoard);
            }
        }
        self.wait = None;
        Ok(())
    }

    fn request(&mut self, ty: &str, body: &[u8]) -> Result<Vec<u8>, PollError> {
        if self.lock.as_ref().is_some_and(|l| !l.exists()) {
            let project = self.board.take().and_then(|b| b.2);
            return Err(self.no_board(project.as_ref()));
        }
        self.kicad
            .request(ty, body)
            .map(|r| r.value)
            .map_err(poll_error)
    }

    /// A request about the board. On an error other than busy or gone the board may be
    /// closed or replaced: it is looked up again at the next poll.
    fn board_request(&mut self, ty: &str, body: &[u8]) -> Result<Vec<u8>, PollError> {
        self.request(ty, body).inspect_err(|e| {
            if !matches!(e, PollError::Busy | PollError::Gone) {
                self.board = None;
            }
        })
    }
}

impl Source for KicadPcb {
    fn snapshot(&mut self) -> Result<Snapshot, PollError> {
        self.may_ask()?;
        if self.board.is_none() || self.polls % DOCUMENT_EVERY == 0 {
            let r = self.request(
                "kiapi.common.commands.GetOpenDocuments",
                &open_documents_request(),
            );
            self.board = match r {
                Ok(v) => decode_board(&v).map_err(bad)?,
                Err(PollError::NoBoard) => None,
                Err(e) => {
                    self.board = None;
                    return Err(e);
                }
            };
            if self.wait.is_some() {
                return Err(PollError::NoBoard); // closed before the request
            }
            self.lock = self
                .board
                .as_ref()
                .and_then(|(_, file, p)| Some(lock_file(&p.as_ref()?.dir.join(file))))
                .filter(|l| l.exists());
        }
        self.polls = self.polls.wrapping_add(1);
        let Some((doc, file, project)) = self.board.clone() else {
            let project = checks::project_from_variables(&self.kicad).map(|(dir, name)| Project {
                dir: PathBuf::from(dir),
                name,
            });
            return Err(self.no_board(project.as_ref()));
        };
        let items = self.board_request("kiapi.common.commands.GetItems", &items_request(&doc))?;
        let f = proto::fields(&items).map_err(bad)?;
        let status = proto::get_uint(&f, 2).map_err(bad)?;
        if status != IRS_OK {
            self.board = None;
            return Err(PollError::NoBoard);
        }
        let mut snap = Snapshot {
            board: file,
            project,
            ..Snapshot::default()
        };
        for a in all(&f, 3).map_err(bad)? {
            if let Some((u, it)) = decode_item(a).map_err(bad)? {
                snap.items.insert(u, it);
            }
        }
        let sel = self.board_request(
            "kiapi.common.commands.GetSelection",
            &selection_request(&doc),
        )?;
        let f = proto::fields(&sel).map_err(bad)?;
        for a in all(&f, 1).map_err(bad)? {
            snap.selection.push(decode_selected(a).map_err(bad)?);
        }
        Ok(snap)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// `tests/fixtures/kicad-10.0.8-activity.txt` (protoc output).
    fn fx() -> HashMap<String, Vec<u8>> {
        include_str!("../../tests/fixtures/kicad-10.0.8-activity.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|l| {
                let (name, hex) = l.split_once(' ').unwrap();
                let bytes = (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                    .collect();
                (name.to_owned(), bytes)
            })
            .collect()
    }

    fn any_of(ty: &str, v: &[u8]) -> Vec<u8> {
        let mut w = Writer::new();
        w.string(1, &format!("type.googleapis.com/{ty}"));
        w.bytes(2, v);
        w.into_bytes()
    }

    #[test]
    fn requests_match_protoc() {
        let f = fx();
        assert_eq!(open_documents_request(), f["get_open_documents_pcb"]);
        assert_eq!(items_request(&f["doc_demo"]), f["get_items_polled_demo"]);
        assert_eq!(selection_request(&f["doc_demo"]), f["get_selection_demo"]);
    }

    #[test]
    fn board_and_project_from_open_documents() {
        let f = fx();
        let (doc, file, project) = decode_board(&f["open_documents_demo"]).unwrap().unwrap();
        assert_eq!(doc, f["doc_demo"]);
        assert_eq!(file, "demo.kicad_pcb");
        let p = project.unwrap();
        assert_eq!(p.dir, PathBuf::from("/fixture/demo"));
        assert_eq!(p.name, "demo");
        assert_eq!(decode_board(&[]).unwrap(), None, "no PCB open");
    }

    #[test]
    fn items_decode() {
        let f = fx();
        let (u, fp) = decode_item(&any_of("kiapi.board.types.FootprintInstance", &f["fp_r5"]))
            .unwrap()
            .unwrap();
        assert_eq!(u, "11111111-1111-4111-8111-111111111111");
        assert_eq!(fp.reference.as_deref(), Some("R5"));
        assert_eq!(fp.pos, Some((102_100_000, -55_000_000)), "negative int64");
        assert_eq!(fp.rot, Some(90.0));
        assert_eq!(fp.props["value"], "10k");
        let (_, t) = decode_item(&any_of("kiapi.board.types.Track", &f["track_gnd"]))
            .unwrap()
            .unwrap();
        assert_eq!(t.net.as_deref(), Some("GND"));
        assert_eq!(t.props["start"], "40000000,40000000");
        assert_eq!(t.props["width"], "250000");
        let (_, v) = decode_item(&any_of("kiapi.board.types.Via", &f["via_vcc"]))
            .unwrap()
            .unwrap();
        assert_eq!(
            (v.pos, v.net.as_deref()),
            (Some((70_000_000, 40_000_000)), Some("VCC"))
        );
        let (_, a) = decode_item(&any_of("kiapi.board.types.Arc", &f["arc_sig"]))
            .unwrap()
            .unwrap();
        assert_eq!(a.props["mid"], "2000000,1000000");
        assert_eq!(a.props["locked"], "2");
        assert_eq!(
            decode_item(&any_of("kiapi.board.types.Pad", &f["pad_1"])).unwrap(),
            None,
            "pads are not polled as items"
        );
    }

    #[test]
    fn selection_decodes_every_type() {
        let f = fx();
        let p = proto::fields(&f["selection_r5_pad"]).unwrap();
        let sel: Vec<Selected> = all(&p, 1)
            .unwrap()
            .into_iter()
            .map(|a| decode_selected(a).unwrap())
            .collect();
        assert_eq!(
            sel,
            vec![
                Selected {
                    uuid: "11111111-1111-4111-8111-111111111111".into(),
                    kind: "footprint".into(),
                    reference: Some("R5".into()),
                },
                Selected {
                    uuid: "77777777-7777-4777-8777-777777777777".into(),
                    kind: "pad".into(),
                    reference: None,
                },
            ]
        );
    }

    #[test]
    fn broken_answers_are_errors() {
        let f = fx();
        let fp = &f["fp_r5"];
        let cut = any_of("kiapi.board.types.FootprintInstance", &fp[..fp.len() - 3]);
        assert_eq!(
            decode_item(&cut).unwrap_err().to_string(),
            "invalid protobuf message: truncated field"
        );
        // Position as a string instead of a message.
        let mut w = Writer::new();
        w.uint(2, 5);
        let bad = any_of("kiapi.board.types.Via", &w.into_bytes());
        assert_eq!(
            decode_item(&bad).unwrap_err().to_string(),
            "invalid protobuf message: field 2 has the wrong wire type"
        );
        assert_eq!(
            poll_error(KicadError::Status {
                code: 7,
                message: "KiCad is busy".into()
            }),
            PollError::Busy
        );
        assert_eq!(poll_error(KicadError::Closed), PollError::Gone);
        assert_eq!(
            poll_error(KicadError::Timeout(5)),
            PollError::Other("activity polling: KiCad did not answer within 5 s".into())
        );
    }
}
