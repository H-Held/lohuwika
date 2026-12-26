// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Owned protobuf message for edits that keep every other field (LoHuWiKa#022): parse an
//! item KiCad sent, change some fields, send it back. Unknown fields stay as they are.
//!
//! ```
//! use lohuwika_mcp::msg::Msg;
//! let mut v = Msg::default();
//! v.set_int64(1, -2_000_000);
//! v.set_int64(2, 5);
//! let back = Msg::parse(&v.encode()).unwrap();
//! assert_eq!(back.int64(1), -2_000_000);
//! ```

use crate::proto::{self, Field, ProtoError};

/// Value of one field.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    /// Wire type 0.
    Varint(u64),
    /// Wire type 1.
    Fixed64(u64),
    /// Wire type 2.
    Bytes(Vec<u8>),
    /// Wire type 5.
    Fixed32(u32),
}

/// A message as a list of fields in wire order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Msg {
    /// `(field number, value)`.
    pub fields: Vec<(u32, Val)>,
}

impl Msg {
    /// Parse a message.
    ///
    /// # Errors
    /// [`ProtoError`].
    pub fn parse(data: &[u8]) -> Result<Self, ProtoError> {
        let fields = proto::fields(data)?
            .into_iter()
            .map(|(n, f)| {
                let v = match f {
                    Field::Varint(x) => Val::Varint(x),
                    Field::Fixed64(x) => Val::Fixed64(x),
                    Field::Bytes(b) => Val::Bytes(b.to_vec()),
                    Field::Fixed32(x) => Val::Fixed32(x),
                };
                (n, v)
            })
            .collect();
        Ok(Self { fields })
    }

    /// Encode, fields in their current order.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let varint = |out: &mut Vec<u8>, mut v: u64| {
            while v >= 0x80 {
                out.push((v as u8) | 0x80);
                v >>= 7;
            }
            out.push(v as u8);
        };
        for (n, v) in &self.fields {
            let n = u64::from(*n) << 3;
            match v {
                Val::Varint(x) => {
                    varint(&mut out, n);
                    varint(&mut out, *x);
                }
                Val::Fixed64(x) => {
                    varint(&mut out, n | 1);
                    out.extend_from_slice(&x.to_le_bytes());
                }
                Val::Bytes(b) => {
                    varint(&mut out, n | 2);
                    varint(&mut out, b.len() as u64);
                    out.extend_from_slice(b);
                }
                Val::Fixed32(x) => {
                    varint(&mut out, n | 5);
                    out.extend_from_slice(&x.to_le_bytes());
                }
            }
        }
        out
    }

    fn last(&self, n: u32) -> Option<&Val> {
        self.fields
            .iter()
            .rev()
            .find(|(k, _)| *k == n)
            .map(|(_, v)| v)
    }

    /// Whether field `n` is present.
    #[must_use]
    pub fn has(&self, n: u32) -> bool {
        self.fields.iter().any(|(k, _)| *k == n)
    }

    /// Varint field; 0 when absent or of another type.
    #[must_use]
    pub fn uint(&self, n: u32) -> u64 {
        match self.last(n) {
            Some(Val::Varint(x)) => *x,
            _ => 0,
        }
    }

    /// `int64` field.
    #[must_use]
    pub fn int64(&self, n: u32) -> i64 {
        self.uint(n) as i64
    }

    /// `double` field; 0.0 when absent.
    #[must_use]
    pub fn double(&self, n: u32) -> f64 {
        match self.last(n) {
            Some(Val::Fixed64(x)) => f64::from_bits(*x),
            _ => 0.0,
        }
    }

    /// Raw bytes of a length-delimited field.
    #[must_use]
    pub fn bytes(&self, n: u32) -> Option<&[u8]> {
        match self.last(n) {
            Some(Val::Bytes(b)) => Some(b),
            _ => None,
        }
    }

    /// String field; empty when absent or not UTF-8.
    #[must_use]
    pub fn string(&self, n: u32) -> String {
        self.bytes(n)
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or_default()
            .to_owned()
    }

    /// Embedded message; `None` when absent.
    ///
    /// # Errors
    /// [`ProtoError`] when the field cannot be read as a message.
    pub fn msg(&self, n: u32) -> Result<Option<Msg>, ProtoError> {
        self.bytes(n).map(Msg::parse).transpose()
    }

    /// All values of a repeated message field.
    ///
    /// # Errors
    /// [`ProtoError`].
    pub fn msgs(&self, n: u32) -> Result<Vec<Msg>, ProtoError> {
        self.fields
            .iter()
            .filter(|(k, _)| *k == n)
            .filter_map(|(_, v)| match v {
                Val::Bytes(b) => Some(Msg::parse(b)),
                _ => None,
            })
            .collect()
    }

    /// Replace field `n` (all its values) by one value, at the place of the first old one.
    pub fn set(&mut self, n: u32, v: Val) {
        match self.fields.iter().position(|(k, _)| *k == n) {
            Some(i) => {
                self.fields[i].1 = v;
                let mut j = 0;
                self.fields.retain(|(k, _)| {
                    j += 1;
                    *k != n || j == i + 1
                });
            }
            None => self.fields.push((n, v)),
        }
    }

    /// Remove field `n`.
    pub fn remove(&mut self, n: u32) {
        self.fields.retain(|(k, _)| *k != n);
    }

    /// Set an embedded message.
    pub fn set_msg(&mut self, n: u32, m: &Msg) {
        self.set(n, Val::Bytes(m.encode()));
    }

    /// Set a string; empty removes it (proto3 default).
    pub fn set_string(&mut self, n: u32, s: &str) {
        if s.is_empty() {
            self.remove(n);
        } else {
            self.set(n, Val::Bytes(s.as_bytes().to_vec()));
        }
    }

    /// Set an `int64`; 0 removes it.
    pub fn set_int64(&mut self, n: u32, v: i64) {
        if v == 0 {
            self.remove(n);
        } else {
            self.set(n, Val::Varint(v as u64));
        }
    }

    /// Set a `double`; 0.0 removes it.
    pub fn set_double(&mut self, n: u32, v: f64) {
        if v.to_bits() == 0 {
            self.remove(n);
        } else {
            self.set(n, Val::Fixed64(v.to_bits()));
        }
    }

    /// Replace all values of repeated message field `n`, at the place of the first old one.
    pub fn set_msgs(&mut self, n: u32, ms: &[Msg]) {
        let at = self.fields.iter().position(|(k, _)| *k == n);
        self.remove(n);
        let at = at.unwrap_or(self.fields.len()).min(self.fields.len());
        for (i, m) in ms.iter().enumerate() {
            self.fields.insert(at + i, (n, Val::Bytes(m.encode())));
        }
    }

    /// Change embedded message `n` in place; an absent one starts empty.
    ///
    /// # Errors
    /// [`ProtoError`] from reading the message, or the error of `f`.
    pub fn edit<E: From<ProtoError>>(
        &mut self,
        n: u32,
        f: impl FnOnce(&mut Msg) -> Result<(), E>,
    ) -> Result<(), E> {
        let mut m = self.msg(n)?.unwrap_or_default();
        f(&mut m)?;
        self.set_msg(n, &m);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::proto::Writer;

    #[test]
    fn truncated_message_is_refused() {
        let mut w = Writer::new();
        w.string(2, "GND");
        let b = w.into_bytes();
        assert_eq!(Msg::parse(&b).unwrap().string(2), "GND");
        assert_eq!(
            Msg::parse(&b[..b.len() - 1]).unwrap_err(),
            ProtoError("truncated field".into())
        );
        // A sub-message that is not one is refused when it is read.
        let m = Msg::parse(&[0x0a, 0x01, 0xff]).unwrap();
        assert_eq!(m.msg(1).unwrap_err(), ProtoError("truncated varint".into()));
    }

    #[test]
    fn unknown_fields_survive_an_edit() {
        let mut w = Writer::new();
        w.string(1, "id");
        let mut pos = Writer::new();
        pos.int64(1, 10);
        pos.int64(2, -20);
        w.message(2, &pos);
        w.uint(99, 7);
        w.double(3, 1.5);
        let mut m = Msg::parse(&w.into_bytes()).unwrap();
        m.edit::<ProtoError>(2, |p| {
            p.set_int64(1, p.int64(1) + 5);
            Ok(())
        })
        .unwrap();
        let back = Msg::parse(&m.encode()).unwrap();
        assert_eq!(back.string(1), "id");
        assert_eq!(back.uint(99), 7);
        assert_eq!(back.double(3), 1.5);
        let p = back.msg(2).unwrap().unwrap();
        assert_eq!((p.int64(1), p.int64(2)), (15, -20));
        assert_eq!(back.fields[1].0, 2, "edited field keeps its place");
    }

    #[test]
    fn set_replaces_all_values_and_defaults_are_removed() {
        let mut m = Msg::default();
        m.fields.push((4, Val::Varint(1)));
        m.fields.push((5, Val::Varint(2)));
        m.fields.push((4, Val::Varint(3)));
        m.set(4, Val::Varint(9));
        assert_eq!(m.fields, vec![(4, Val::Varint(9)), (5, Val::Varint(2))]);
        m.set_int64(5, 0);
        m.set_string(6, "");
        m.set_double(7, 0.0);
        assert_eq!(m.fields, vec![(4, Val::Varint(9))]);
        m.set_msgs(8, &[Msg::default(), Msg::default()]);
        assert_eq!(m.msgs(8).unwrap().len(), 2);
        assert!(Msg::parse(&[0x0A, 0x05]).is_err());
        assert_eq!(m.msg(4).unwrap(), None, "a varint is not a message");
    }
}
