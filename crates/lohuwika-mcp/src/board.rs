// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The open board over the KiCad IPC API (LoHuWiKa#022): document, items, nets, commits.
//! Messages of KiCad 10.0.8 (`common/commands/editor_commands.proto`,
//! `board/board_commands.proto`, `board/board_types.proto`), own encoding.

use crate::error::McpError;
use crate::kicad::{KicadClient, TYPE_URL_PREFIX};
use crate::msg::Msg;
use crate::proto::{self, ProtoError, Writer};

/// `DocumentType.DOCTYPE_PCB`.
pub const DOCTYPE_PCB: u64 = 3;
/// `KiCadObjectType.KOT_PCB_FOOTPRINT`.
pub const KOT_PCB_FOOTPRINT: u64 = 1;
/// `ItemRequestStatus.IRS_OK`.
pub const IRS_OK: u64 = 1;
/// `ItemStatusCode.ISC_OK`.
pub const ISC_OK: u64 = 1;
/// `ItemDeletionStatus.IDS_OK`.
pub const IDS_OK: u64 = 1;
/// `CommitAction.CMA_COMMIT`.
pub const CMA_COMMIT: u64 = 1;
/// `CommitAction.CMA_DROP`.
pub const CMA_DROP: u64 = 2;
/// `LockedState.LS_LOCKED`.
pub const LS_LOCKED: u64 = 2;
/// `LockedState.LS_UNLOCKED`.
pub const LS_UNLOCKED: u64 = 1;

/// Text when KiCad has no board open.
pub const NO_DOCUMENT: &str = "no open document";
/// Text for an item ID that the board does not have.
pub const NOT_PRESENT: &str = "the requested item ID is not present in the given document";

/// Full protobuf names of the board item types used here.
pub mod types {
    /// Footprint on the board.
    pub const FOOTPRINT: &str = "kiapi.board.types.FootprintInstance";
    /// Straight track segment.
    pub const TRACK: &str = "kiapi.board.types.Track";
    /// Arc track.
    pub const ARC: &str = "kiapi.board.types.Arc";
    /// Via.
    pub const VIA: &str = "kiapi.board.types.Via";
    /// Pad (inside a footprint).
    pub const PAD: &str = "kiapi.board.types.Pad";
    /// Graphic shape.
    pub const SHAPE: &str = "kiapi.board.types.BoardGraphicShape";
    /// Text.
    pub const TEXT: &str = "kiapi.board.types.BoardText";
    /// Text box.
    pub const TEXTBOX: &str = "kiapi.board.types.BoardTextBox";
    /// Field of a footprint.
    pub const FIELD: &str = "kiapi.board.types.Field";
    /// Zone or rule area.
    pub const ZONE: &str = "kiapi.board.types.Zone";
    /// Dimension.
    pub const DIMENSION: &str = "kiapi.board.types.Dimension";
    /// Group.
    pub const GROUP: &str = "kiapi.board.types.Group";
    /// 3D model of a footprint.
    pub const MODEL: &str = "kiapi.board.types.Footprint3DModel";
}

/// Short name of an item type for texts (`footprint`, `track`, ...).
#[must_use]
pub fn kind_name(type_name: &str) -> &str {
    match type_name {
        types::FOOTPRINT => "footprint",
        types::TRACK => "track",
        types::ARC => "arc",
        types::VIA => "via",
        types::PAD => "pad",
        types::SHAPE => "shape",
        types::TEXT => "text",
        types::TEXTBOX => "text box",
        types::FIELD => "field",
        types::ZONE => "zone",
        types::DIMENSION => "dimension",
        types::GROUP => "group",
        other => other.rsplit('.').next().unwrap_or(other),
    }
}

/// Field number of `locked` (`LockedState`) per item type; `None`: unknown type.
#[must_use]
pub fn lock_field(type_name: &str) -> Option<u32> {
    Some(match type_name {
        types::FOOTPRINT | types::TRACK | types::SHAPE | types::TEXT | types::GROUP => 5,
        types::ARC => 6,
        types::VIA | types::TEXTBOX => 4,
        types::PAD | types::DIMENSION => 2,
        types::ZONE => 12,
        _ => return None,
    })
}

/// One board item as KiCad sent it.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Full protobuf name of the item message.
    pub type_name: String,
    /// The item.
    pub msg: Msg,
}

impl Item {
    /// Decode a `google.protobuf.Any`.
    ///
    /// # Errors
    /// [`ProtoError`].
    pub fn from_any(any: &[u8]) -> Result<Self, ProtoError> {
        let f = proto::fields(any)?;
        let url = proto::get_string(&f, 1)?;
        let type_name = url
            .rsplit_once('/')
            .map_or(url.as_str(), |(_, n)| n)
            .to_owned();
        let msg = Msg::parse(proto::get_bytes(&f, 2)?.unwrap_or_default())?;
        Ok(Self { type_name, msg })
    }

    /// Encode as `google.protobuf.Any`.
    #[must_use]
    pub fn to_any(&self) -> Writer {
        any(&self.type_name, &self.msg.encode())
    }

    /// UUID (`id.value`, field 1 of every item type used here).
    #[must_use]
    pub fn uuid(&self) -> String {
        self.msg
            .msg(1)
            .ok()
            .flatten()
            .map(|k| k.string(1))
            .unwrap_or_default()
    }

    /// Whether KiCad marks the item as locked (`LS_LOCKED`).
    #[must_use]
    pub fn locked(&self) -> bool {
        lock_field(&self.type_name).is_some_and(|n| self.msg.uint(n) == LS_LOCKED)
    }

    /// Reference designator of a footprint (`reference_field.text.text.text`).
    #[must_use]
    pub fn reference(&self) -> Option<String> {
        if self.type_name != types::FOOTPRINT {
            return None;
        }
        field_value(&self.msg.msg(7).ok()??)
    }
}

/// Text of a `Field` (`text.text.text`).
#[must_use]
pub fn field_value(field: &Msg) -> Option<String> {
    Some(field.msg(3).ok()??.msg(2).ok()??.string(5))
}

/// `google.protobuf.Any { type_url, value }`.
#[must_use]
pub fn any(type_name: &str, value: &[u8]) -> Writer {
    let mut w = Writer::new();
    w.string(1, &format!("{TYPE_URL_PREFIX}{type_name}"));
    if !value.is_empty() {
        w.bytes(2, value);
    }
    w
}

/// `KIID { value }`.
#[must_use]
pub fn kiid(id: &str) -> Writer {
    let mut w = Writer::new();
    w.string(1, id);
    w
}

/// A new random UUID (version 4), as KiCad writes KIIDs.
///
/// # Errors
/// No random numbers from the system.
pub fn new_uuid() -> Result<String, McpError> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b)
        .map_err(|e| McpError::internal(format!("no random numbers from the system: {e}")))?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    ))
}

fn bad_answer(e: ProtoError) -> McpError {
    McpError::kicad_error(format!("unexpected answer from KiCad: {e}"))
}

/// The board open in KiCad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// `DocumentSpecifier` as KiCad sent it (sent back unchanged in every request).
    pub document: Vec<u8>,
    /// `board_filename`, for example `demo.kicad_pcb`.
    pub file_name: String,
    /// `project.path`: folder of the project.
    pub project_dir: String,
}

impl Board {
    /// `ItemHeader { document }`.
    #[must_use]
    pub fn header(&self) -> Writer {
        let mut h = Writer::new();
        h.bytes(1, &self.document);
        h
    }
}

/// Board access with one KiCad client.
pub struct Pcb<'a> {
    /// KiCad.
    pub kicad: &'a KicadClient,
}

/// `ItemStatus { code, error_message }` of a create or update result.
fn item_status(result: &[u8]) -> Result<(u64, String), ProtoError> {
    let f = proto::fields(result)?;
    match proto::get_bytes(&f, 1)? {
        Some(s) => {
            let s = proto::fields(s)?;
            Ok((proto::get_uint(&s, 1)?, proto::get_string(&s, 2)?))
        }
        None => Ok((0, String::new())),
    }
}

/// Name of an `ItemStatusCode`.
#[must_use]
pub fn item_status_name(code: u64) -> &'static str {
    match code {
        1 => "ISC_OK",
        2 => "ISC_INVALID_TYPE",
        3 => "ISC_EXISTING",
        4 => "ISC_NONEXISTENT",
        5 => "ISC_IMMUTABLE",
        7 => "ISC_INVALID_DATA",
        _ => "ISC_UNKNOWN",
    }
}

/// Name of an `ItemRequestStatus`.
#[must_use]
pub fn request_status_name(code: u64) -> &'static str {
    match code {
        1 => "IRS_OK",
        2 => "IRS_DOCUMENT_NOT_FOUND",
        3 => "IRS_FIELD_MASK_INVALID",
        _ => "IRS_UNKNOWN",
    }
}

impl Pcb<'_> {
    /// The open board (`GetOpenDocuments`, type PCB). KiCad without a PCB editor answers
    /// `AS_UNHANDLED`; that and an empty list give [`NO_DOCUMENT`].
    ///
    /// # Errors
    /// [`NO_DOCUMENT`] (`document_not_open`) or the KiCad error.
    pub fn open_board(&self) -> Result<Board, McpError> {
        let r = match self.kicad.request(
            "kiapi.common.commands.GetOpenDocuments",
            &open_documents_request(),
        ) {
            Ok(r) => r,
            Err(crate::kicad::KicadError::Status { code, .. })
                if code == crate::kicad::AS_UNHANDLED =>
            {
                return Err(McpError::document_not_open(NO_DOCUMENT));
            }
            Err(e) => return Err(e.into()),
        };
        let f = proto::fields(&r.value).map_err(bad_answer)?;
        for d in proto::get_all_bytes(&f, 1).map_err(bad_answer)? {
            let m = Msg::parse(d).map_err(bad_answer)?;
            let file_name = m.string(4);
            if m.uint(1) != DOCTYPE_PCB || file_name.is_empty() {
                continue;
            }
            let project_dir = m
                .msg(5)
                .map_err(bad_answer)?
                .map(|p| p.string(2))
                .unwrap_or_default();
            return Ok(Board {
                document: d.to_vec(),
                file_name,
                project_dir,
            });
        }
        Err(McpError::document_not_open(NO_DOCUMENT))
    }

    fn items_answer(&self, value: &[u8]) -> Result<Vec<Item>, McpError> {
        let f = proto::fields(value).map_err(bad_answer)?;
        let status = proto::get_uint(&f, 2).map_err(bad_answer)?;
        if status != IRS_OK {
            return Err(McpError::kicad_error(format!(
                "KiCad answered {}",
                request_status_name(status)
            )));
        }
        proto::get_all_bytes(&f, 3)
            .map_err(bad_answer)?
            .into_iter()
            .map(|a| Item::from_any(a).map_err(bad_answer))
            .collect()
    }

    /// Items by UUID (`GetItemsById`). Every UUID must exist, else [`NOT_PRESENT`]
    /// (`edit_refused`); KiCad's `none of the requested IDs were found or valid` is mapped
    /// to the same text.
    ///
    /// # Errors
    /// [`NOT_PRESENT`] or the KiCad error.
    pub fn items_by_id(&self, board: &Board, ids: &[String]) -> Result<Vec<Item>, McpError> {
        let r = match self.kicad.request(
            "kiapi.common.commands.GetItemsById",
            &items_by_id_request(board, ids),
        ) {
            Ok(r) => r,
            Err(crate::kicad::KicadError::Status { code: 3, message })
                if message == "none of the requested IDs were found or valid" =>
            {
                return Err(McpError::edit_refused(NOT_PRESENT));
            }
            Err(e) => return Err(e.into()),
        };
        let items = self.items_answer(&r.value)?;
        let mut out = Vec::new();
        for id in ids {
            let found = items
                .iter()
                .find(|i| i.uuid().eq_ignore_ascii_case(id))
                .ok_or_else(|| McpError::edit_refused(NOT_PRESENT))?;
            out.push(found.clone());
        }
        Ok(out)
    }

    /// All items of the given `KiCadObjectType`s (`GetItems`).
    ///
    /// # Errors
    /// The KiCad error.
    pub fn items(&self, board: &Board, kinds: &[u64]) -> Result<Vec<Item>, McpError> {
        let r = self.kicad.request(
            "kiapi.common.commands.GetItems",
            &items_request_by_type(board, kinds),
        )?;
        self.items_answer(&r.value)
    }

    /// Net names of the board (`GetNets`).
    ///
    /// # Errors
    /// The KiCad error.
    pub fn nets(&self, board: &Board) -> Result<Vec<String>, McpError> {
        let r = self
            .kicad
            .request("kiapi.board.commands.GetNets", &nets_request(board))?;
        let f = proto::fields(&r.value).map_err(bad_answer)?;
        proto::get_all_bytes(&f, 1)
            .map_err(bad_answer)?
            .into_iter()
            .map(|n| Ok(Msg::parse(n).map_err(bad_answer)?.string(2)))
            .collect()
    }
}

/// Writes of one tool call, sent inside one commit.
#[derive(Debug, Clone, Default)]
pub struct Writes {
    /// New items.
    pub create: Vec<Item>,
    /// Changed items (complete, as they shall be).
    pub update: Vec<Item>,
    /// UUIDs to delete.
    pub delete: Vec<String>,
}

/// Result of a commit.
#[derive(Debug, Clone, PartialEq)]
pub struct Committed {
    /// `BeginCommitResponse.id`.
    pub commit_id: String,
    /// UUIDs of the created items, as KiCad answered.
    pub created: Vec<String>,
    /// Updated items, as KiCad answered.
    pub updated: Vec<Item>,
}

/// `GetOpenDocuments { type: DOCTYPE_PCB }`.
#[must_use]
pub fn open_documents_request() -> Vec<u8> {
    let mut w = Writer::new();
    w.uint(1, DOCTYPE_PCB);
    w.into_bytes()
}

/// `GetItemsById { header, items }`.
#[must_use]
pub fn items_by_id_request(board: &Board, ids: &[String]) -> Vec<u8> {
    let mut w = Writer::new();
    w.message(1, &board.header());
    for id in ids {
        w.message(2, &kiid(id));
    }
    w.into_bytes()
}

/// `GetItems { header, types }`.
#[must_use]
pub fn items_request_by_type(board: &Board, kinds: &[u64]) -> Vec<u8> {
    let mut w = Writer::new();
    w.message(1, &board.header());
    w.packed(2, kinds);
    w.into_bytes()
}

/// `GetNets { board }`.
#[must_use]
pub fn nets_request(board: &Board) -> Vec<u8> {
    let mut w = Writer::new();
    w.bytes(1, &board.document);
    w.into_bytes()
}

/// `BeginCommit { header }`.
#[must_use]
pub fn begin_commit(board: &Board) -> Vec<u8> {
    let mut w = Writer::new();
    w.message(1, &board.header());
    w.into_bytes()
}

/// `EndCommit { id, action, message, header }`.
#[must_use]
pub fn end_commit(board: &Board, id: &str, action: u64, message: &str) -> Vec<u8> {
    let mut w = Writer::new();
    w.message(1, &kiid(id));
    w.uint(2, action);
    w.string(3, message);
    w.message(4, &board.header());
    w.into_bytes()
}

/// `CreateItems` or `UpdateItems { header, items }`.
#[must_use]
pub fn items_request(board: &Board, items: &[Item]) -> Vec<u8> {
    let mut w = Writer::new();
    w.message(1, &board.header());
    for i in items {
        w.message(2, &i.to_any());
    }
    w.into_bytes()
}

/// `DeleteItems { header, item_ids }`.
#[must_use]
pub fn delete_request(board: &Board, ids: &[String]) -> Vec<u8> {
    let mut w = Writer::new();
    w.message(1, &board.header());
    for id in ids {
        w.message(2, &kiid(id));
    }
    w.into_bytes()
}

/// Check a `CreateItemsResponse` or `UpdateItemsResponse`; returns the items KiCad sent
/// back. A refused item gives KiCad's text unchanged.
fn check_items_response(value: &[u8]) -> Result<Vec<Item>, McpError> {
    let f = proto::fields(value).map_err(bad_answer)?;
    let status = proto::get_uint(&f, 2).map_err(bad_answer)?;
    if status != IRS_OK {
        return Err(McpError::kicad_error(format!(
            "KiCad answered {}",
            request_status_name(status)
        )));
    }
    let mut out = Vec::new();
    for r in proto::get_all_bytes(&f, 3).map_err(bad_answer)? {
        let (code, text) = item_status(r).map_err(bad_answer)?;
        if code != ISC_OK {
            return Err(McpError::kicad_error(if text.is_empty() {
                format!("KiCad answered {}", item_status_name(code))
            } else {
                text
            }));
        }
        let rf = proto::fields(r).map_err(bad_answer)?;
        if let Some(a) = proto::get_bytes(&rf, 2).map_err(bad_answer)? {
            out.push(Item::from_any(a).map_err(bad_answer)?);
        }
    }
    Ok(out)
}

fn check_delete_response(value: &[u8]) -> Result<(), McpError> {
    let f = proto::fields(value).map_err(bad_answer)?;
    let status = proto::get_uint(&f, 2).map_err(bad_answer)?;
    if status != IRS_OK {
        return Err(McpError::kicad_error(format!(
            "KiCad answered {}",
            request_status_name(status)
        )));
    }
    for r in proto::get_all_bytes(&f, 3).map_err(bad_answer)? {
        let rf = proto::fields(r).map_err(bad_answer)?;
        match proto::get_uint(&rf, 2).map_err(bad_answer)? {
            IDS_OK => {}
            2 => return Err(McpError::kicad_error(NOT_PRESENT)),
            3 => return Err(McpError::kicad_error("KiCad answered IDS_IMMUTABLE")),
            _ => return Err(McpError::kicad_error("KiCad answered IDS_UNKNOWN")),
        }
    }
    Ok(())
}

impl Pcb<'_> {
    /// Send `writes` as one commit with `message`: `BeginCommit`, then `CreateItems`,
    /// `UpdateItems`, `DeleteItems` (only those with items), then `EndCommit`. Any failure
    /// after `BeginCommit` drops the commit (`CMA_DROP`) and returns the first error.
    ///
    /// # Errors
    /// The KiCad error, unchanged.
    pub fn commit(
        &self,
        board: &Board,
        message: &str,
        writes: &Writes,
    ) -> Result<Committed, McpError> {
        let r = self
            .kicad
            .request("kiapi.common.commands.BeginCommit", &begin_commit(board))?;
        let id = Msg::parse(&r.value)
            .ok()
            .and_then(|m| m.msg(1).ok().flatten())
            .map(|k| k.string(1))
            .unwrap_or_default();
        if id.is_empty() {
            self.drop_commit(board, &id);
            return Err(McpError::kicad_error(
                "unexpected answer from KiCad: BeginCommit gave no commit id",
            ));
        }
        match self.send(board, writes) {
            Ok((created, updated)) => match self.kicad.request(
                "kiapi.common.commands.EndCommit",
                &end_commit(board, &id, CMA_COMMIT, message),
            ) {
                Ok(_) => Ok(Committed {
                    commit_id: id,
                    created,
                    updated,
                }),
                Err(e) => {
                    self.drop_commit(board, &id);
                    Err(e.into())
                }
            },
            Err(e) => {
                self.drop_commit(board, &id);
                Err(e)
            }
        }
    }

    fn drop_commit(&self, board: &Board, id: &str) {
        // KiCad may be gone already; the first error is what the caller gets.
        let _ = self.kicad.request(
            "kiapi.common.commands.EndCommit",
            &end_commit(board, id, CMA_DROP, ""),
        );
    }

    fn send(&self, board: &Board, w: &Writes) -> Result<(Vec<String>, Vec<Item>), McpError> {
        let mut created = Vec::new();
        let mut updated = Vec::new();
        if !w.create.is_empty() {
            let r = self.kicad.request(
                "kiapi.common.commands.CreateItems",
                &items_request(board, &w.create),
            )?;
            created = check_items_response(&r.value)?
                .iter()
                .map(Item::uuid)
                .collect();
        }
        if !w.update.is_empty() {
            let r = self.kicad.request(
                "kiapi.common.commands.UpdateItems",
                &items_request(board, &w.update),
            )?;
            updated = check_items_response(&r.value)?;
        }
        if !w.delete.is_empty() {
            let r = self.kicad.request(
                "kiapi.common.commands.DeleteItems",
                &delete_request(board, &w.delete),
            )?;
            check_delete_response(&r.value)?;
        }
        Ok((created, updated))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn uuid_v4_format() {
        let a = new_uuid().unwrap();
        let b = new_uuid().unwrap();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(&a[14..15], "4");
        assert!("89ab".contains(&a[19..20]), "{a}");
    }

    #[test]
    fn kinds_and_locks() {
        assert_eq!(kind_name(types::VIA), "via");
        assert_eq!(kind_name("kiapi.board.types.Barcode"), "Barcode");
        assert_eq!(lock_field(types::ZONE), Some(12));
        assert_eq!(lock_field("kiapi.board.types.Barcode"), None);
        let mut m = Msg::default();
        m.set_msg(1, &Msg::parse(&kiid("u1").into_bytes()).unwrap());
        m.set(5, crate::msg::Val::Varint(LS_LOCKED));
        let i = Item {
            type_name: types::TRACK.into(),
            msg: m,
        };
        assert!(i.locked());
        assert_eq!(i.uuid(), "u1");
        let back = Item::from_any(&i.to_any().into_bytes()).unwrap();
        assert_eq!(back, i);
    }

    #[test]
    fn refused_items_give_the_kicad_text() {
        let mut st = Writer::new();
        st.uint(1, 7);
        st.string(
            2,
            "attempted to add item with no overlapping layers with the board",
        );
        let mut res = Writer::new();
        res.message(1, &st);
        let mut w = Writer::new();
        w.uint(2, IRS_OK);
        w.message(3, &res);
        assert_eq!(
            check_items_response(&w.into_bytes()).unwrap_err().message,
            "attempted to add item with no overlapping layers with the board"
        );
        let mut st = Writer::new();
        st.uint(1, 2);
        let mut res = Writer::new();
        res.message(1, &st);
        let mut w = Writer::new();
        w.uint(2, IRS_OK);
        w.message(3, &res);
        assert_eq!(
            check_items_response(&w.into_bytes()).unwrap_err().message,
            "KiCad answered ISC_INVALID_TYPE"
        );
        let mut w = Writer::new();
        w.uint(2, 2);
        assert_eq!(
            check_delete_response(&w.into_bytes()).unwrap_err().message,
            "KiCad answered IRS_DOCUMENT_NOT_FOUND"
        );
    }
}
