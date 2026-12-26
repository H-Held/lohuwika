// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Minimal protobuf wire format (proto3): what the KiCad IPC messages need.
//!
//! Only varint, 64-bit, length-delimited and 32-bit fields. Groups are refused. Proto3
//! rules: scalar fields with the default value are not written.
//!
//! ```
//! use lohuwika_mcp::proto::{fields, Field, Writer};
//! let mut w = Writer::new();
//! w.uint(1, 10);
//! w.string(4, "10.0.8");
//! let bytes = w.into_bytes();
//! let f = fields(&bytes).unwrap();
//! assert_eq!(f[0], (1, Field::Varint(10)));
//! assert_eq!(f[1], (4, Field::Bytes(b"10.0.8")));
//! ```

use std::fmt;

/// A protobuf message that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtoError(pub String);

impl fmt::Display for ProtoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid protobuf message: {}", self.0)
    }
}

impl std::error::Error for ProtoError {}

/// Builds one message.
#[derive(Debug, Default, Clone)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    /// Empty message.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn varint(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.buf.push((v as u8) | 0x80);
            v >>= 7;
        }
        self.buf.push(v as u8);
    }

    fn key(&mut self, field: u32, wire_type: u8) {
        self.varint((u64::from(field) << 3) | u64::from(wire_type));
    }

    /// Unsigned integer or enum field; `0` is not written.
    pub fn uint(&mut self, field: u32, v: u64) {
        if v != 0 {
            self.key(field, 0);
            self.varint(v);
        }
    }

    /// String field; an empty string is not written.
    pub fn string(&mut self, field: u32, v: &str) {
        if !v.is_empty() {
            self.bytes(field, v.as_bytes());
        }
    }

    /// Length-delimited field, always written (also when empty).
    pub fn bytes(&mut self, field: u32, v: &[u8]) {
        self.key(field, 2);
        self.varint(v.len() as u64);
        self.buf.extend_from_slice(v);
    }

    /// Signed 64-bit integer field (`int64`, two's complement varint); `0` is not written.
    pub fn int64(&mut self, field: u32, v: i64) {
        self.uint(field, v as u64);
    }

    /// `double` field (wire type 1); `0.0` is not written.
    pub fn double(&mut self, field: u32, v: f64) {
        if v.to_bits() != 0 {
            self.key(field, 1);
            self.buf.extend_from_slice(&v.to_le_bytes());
        }
    }

    /// `bool` field; `false` is not written.
    pub fn boolean(&mut self, field: u32, v: bool) {
        self.uint(field, u64::from(v));
    }

    /// Packed repeated varint field (proto3 default for repeated enums); empty: not written.
    pub fn packed(&mut self, field: u32, values: &[u64]) {
        if values.is_empty() {
            return;
        }
        let mut inner = Writer::new();
        for v in values {
            inner.varint(*v);
        }
        self.bytes(field, &inner.buf);
    }

    /// Embedded message, always written (presence matters for messages).
    pub fn message(&mut self, field: u32, m: &Writer) {
        self.bytes(field, &m.buf);
    }

    /// The encoded message.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

/// Value of one field on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field<'a> {
    /// Wire type 0.
    Varint(u64),
    /// Wire type 1.
    Fixed64(u64),
    /// Wire type 2: string, bytes, embedded message or packed list.
    Bytes(&'a [u8]),
    /// Wire type 5.
    Fixed32(u32),
}

fn read_varint(data: &[u8], pos: &mut usize) -> Result<u64, ProtoError> {
    let mut v: u64 = 0;
    for shift in (0..64).step_by(7) {
        let Some(&b) = data.get(*pos) else {
            return Err(ProtoError("truncated varint".into()));
        };
        *pos += 1;
        v |= u64::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Ok(v);
        }
    }
    Err(ProtoError("varint longer than 10 bytes".into()))
}

fn take<'a>(data: &'a [u8], pos: &mut usize, n: u64) -> Result<&'a [u8], ProtoError> {
    let n = usize::try_from(n).map_err(|_| ProtoError("field too long".into()))?;
    let end = pos
        .checked_add(n)
        .filter(|&e| e <= data.len())
        .ok_or_else(|| ProtoError("truncated field".into()))?;
    let s = &data[*pos..end];
    *pos = end;
    Ok(s)
}

/// All fields of a message in wire order, as `(field number, value)`.
///
/// # Errors
/// [`ProtoError`] for truncated data, field number 0, groups or unknown wire types.
pub fn fields(data: &[u8]) -> Result<Vec<(u32, Field<'_>)>, ProtoError> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < data.len() {
        let key = read_varint(data, &mut pos)?;
        let field = u32::try_from(key >> 3).map_err(|_| ProtoError("bad field number".into()))?;
        if field == 0 {
            return Err(ProtoError("field number 0".into()));
        }
        let value = match key & 7 {
            0 => Field::Varint(read_varint(data, &mut pos)?),
            1 => {
                let b = take(data, &mut pos, 8)?;
                let mut a = [0u8; 8];
                a.copy_from_slice(b);
                Field::Fixed64(u64::from_le_bytes(a))
            }
            2 => {
                let n = read_varint(data, &mut pos)?;
                Field::Bytes(take(data, &mut pos, n)?)
            }
            5 => {
                let b = take(data, &mut pos, 4)?;
                let mut a = [0u8; 4];
                a.copy_from_slice(b);
                Field::Fixed32(u32::from_le_bytes(a))
            }
            t => return Err(ProtoError(format!("unsupported wire type {t}"))),
        };
        out.push((field, value));
    }
    Ok(out)
}

/// Last value of a string field (proto3: the last one wins); `""` when absent.
///
/// # Errors
/// [`ProtoError`] when the field is not length-delimited or not UTF-8.
pub fn get_string(f: &[(u32, Field<'_>)], field: u32) -> Result<String, ProtoError> {
    match get_bytes(f, field)? {
        None => Ok(String::new()),
        Some(b) => String::from_utf8(b.to_vec())
            .map_err(|_| ProtoError(format!("field {field} is not UTF-8"))),
    }
}

/// Last value of a length-delimited field; `None` when absent.
///
/// # Errors
/// [`ProtoError`] when the field has another wire type.
pub fn get_bytes<'a>(f: &[(u32, Field<'a>)], field: u32) -> Result<Option<&'a [u8]>, ProtoError> {
    let mut found = None;
    for (n, v) in f {
        if *n == field {
            match v {
                Field::Bytes(b) => found = Some(*b),
                _ => return Err(ProtoError(format!("field {field} has the wrong wire type"))),
            }
        }
    }
    Ok(found)
}

/// Last value of a varint field; `0` when absent.
///
/// # Errors
/// [`ProtoError`] when the field has another wire type.
pub fn get_uint(f: &[(u32, Field<'_>)], field: u32) -> Result<u64, ProtoError> {
    let mut found = 0;
    for (n, v) in f {
        if *n == field {
            match v {
                Field::Varint(x) => found = *x,
                _ => return Err(ProtoError(format!("field {field} has the wrong wire type"))),
            }
        }
    }
    Ok(found)
}

/// Last value of an `int64` field; `0` when absent.
///
/// # Errors
/// [`ProtoError`] when the field has another wire type.
pub fn get_int64(f: &[(u32, Field<'_>)], field: u32) -> Result<i64, ProtoError> {
    get_uint(f, field).map(|v| v as i64)
}

/// Last value of a `double` field; `0.0` when absent.
///
/// # Errors
/// [`ProtoError`] when the field has another wire type.
pub fn get_double(f: &[(u32, Field<'_>)], field: u32) -> Result<f64, ProtoError> {
    let mut found = 0.0;
    for (n, v) in f {
        if *n == field {
            match v {
                Field::Fixed64(x) => found = f64::from_bits(*x),
                _ => return Err(ProtoError(format!("field {field} has the wrong wire type"))),
            }
        }
    }
    Ok(found)
}

/// All values of a repeated length-delimited field (embedded messages), in order.
///
/// # Errors
/// [`ProtoError`] when a value has another wire type.
pub fn get_all_bytes<'a>(
    f: &[(u32, Field<'a>)],
    field: u32,
) -> Result<Vec<&'a [u8]>, ProtoError> {
    let mut out = Vec::new();
    for (n, v) in f {
        if *n == field {
            let Field::Bytes(b) = v else {
                return Err(ProtoError(format!("field {field} has the wrong wire type")));
            };
            out.push(*b);
        }
    }
    Ok(out)
}

/// All values of a repeated varint field, packed or not.
///
/// # Errors
/// [`ProtoError`] for a broken packed list.
pub fn get_uints(f: &[(u32, Field<'_>)], field: u32) -> Result<Vec<u64>, ProtoError> {
    let mut out = Vec::new();
    for (n, v) in f {
        if *n == field {
            match v {
                Field::Varint(x) => out.push(*x),
                Field::Bytes(b) => {
                    let mut pos = 0;
                    while pos < b.len() {
                        out.push(read_varint(b, &mut pos)?);
                    }
                }
                _ => return Err(ProtoError(format!("field {field} has the wrong wire type"))),
            }
        }
    }
    Ok(out)
}

/// All values of a repeated string field.
///
/// # Errors
/// [`ProtoError`] when a value is not length-delimited or not UTF-8.
pub fn get_strings(f: &[(u32, Field<'_>)], field: u32) -> Result<Vec<String>, ProtoError> {
    let mut out = Vec::new();
    for (n, v) in f {
        if *n == field {
            let Field::Bytes(b) = v else {
                return Err(ProtoError(format!("field {field} has the wrong wire type")));
            };
            out.push(
                String::from_utf8(b.to_vec())
                    .map_err(|_| ProtoError(format!("field {field} is not UTF-8")))?,
            );
        }
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn varint_round_trip() {
        for v in [
            1u64,
            127,
            128,
            300,
            16_383,
            16_384,
            u64::from(u32::MAX),
            u64::MAX,
        ] {
            let mut w = Writer::new();
            w.uint(3, v);
            let b = w.into_bytes();
            assert_eq!(fields(&b).unwrap(), vec![(3, Field::Varint(v))], "{v}");
        }
        // 300 = 0xAC 0x02 (protobuf encoding guide).
        let mut w = Writer::new();
        w.uint(1, 300);
        assert_eq!(w.into_bytes(), vec![0x08, 0xAC, 0x02]);
    }

    #[test]
    fn defaults_are_not_written() {
        let mut w = Writer::new();
        w.uint(1, 0);
        w.string(2, "");
        assert!(w.into_bytes().is_empty());
        let mut w = Writer::new();
        w.message(1, &Writer::new());
        assert_eq!(w.into_bytes(), vec![0x0A, 0x00]);
    }

    #[test]
    fn truncated_and_invalid_data_is_refused() {
        assert_eq!(
            fields(&[0x0A, 0x05, b'a']).unwrap_err().to_string(),
            "invalid protobuf message: truncated field"
        );
        assert_eq!(
            fields(&[0x08, 0x80]).unwrap_err().to_string(),
            "invalid protobuf message: truncated varint"
        );
        assert_eq!(
            fields(&[0x0B]).unwrap_err().to_string(),
            "invalid protobuf message: unsupported wire type 3"
        );
        assert_eq!(
            fields(&[0x00, 0x00]).unwrap_err().to_string(),
            "invalid protobuf message: field number 0"
        );
        assert_eq!(
            fields(&[0x08; 11]).unwrap_err().to_string(),
            "invalid protobuf message: truncated varint"
        );
        assert_eq!(
            fields(&[0x08, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01])
                .unwrap_err()
                .to_string(),
            "invalid protobuf message: varint longer than 10 bytes"
        );
    }

    #[test]
    fn signed_double_bool_and_packed_round_trip() {
        let mut w = Writer::new();
        w.int64(1, -5);
        w.double(2, 90.5);
        w.boolean(3, true);
        w.packed(4, &[3, 34, 300]);
        w.int64(5, 0);
        w.double(6, 0.0);
        w.boolean(7, false);
        w.packed(8, &[]);
        let b = w.into_bytes();
        let f = fields(&b).unwrap();
        assert_eq!(f.len(), 4, "defaults are not written");
        assert_eq!(get_int64(&f, 1).unwrap(), -5);
        assert_eq!(get_double(&f, 2).unwrap(), 90.5);
        assert_eq!(get_uint(&f, 3).unwrap(), 1);
        assert_eq!(get_uints(&f, 4).unwrap(), vec![3, 34, 300]);
        // -5 as int64: 10-byte varint (protobuf encoding guide).
        let mut w = Writer::new();
        w.int64(1, -1);
        assert_eq!(w.into_bytes().len(), 11);
        assert_eq!(
            get_double(&f, 1).unwrap_err().to_string(),
            "invalid protobuf message: field 1 has the wrong wire type"
        );
        assert_eq!(get_all_bytes(&f, 4).unwrap().len(), 1);
        assert!(get_all_bytes(&f, 1).is_err());
    }

    #[test]
    fn getters_check_wire_types() {
        let mut w = Writer::new();
        w.uint(1, 5);
        w.string(2, "a");
        w.string(2, "b");
        let b = w.into_bytes();
        let f = fields(&b).unwrap();
        assert_eq!(get_uint(&f, 1).unwrap(), 5);
        assert_eq!(get_string(&f, 2).unwrap(), "b");
        assert_eq!(get_strings(&f, 2).unwrap(), vec!["a", "b"]);
        assert_eq!(get_string(&f, 9).unwrap(), "");
        assert_eq!(
            get_string(&f, 1).unwrap_err().to_string(),
            "invalid protobuf message: field 1 has the wrong wire type"
        );
        assert_eq!(
            get_uint(&f, 2).unwrap_err().to_string(),
            "invalid protobuf message: field 2 has the wrong wire type"
        );
        let bad = [0x12, 0x01, 0xff];
        let f = fields(&bad).unwrap();
        assert_eq!(
            get_string(&f, 2).unwrap_err().to_string(),
            "invalid protobuf message: field 2 is not UTF-8"
        );
    }
}
