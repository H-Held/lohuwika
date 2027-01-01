// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! TOML documents as an owned tree with source positions.
//!
//! The text is parsed with `toml_edit`; the tree is copied into this module's
//! types so that the checks work on one simple model. Positions are 1-based
//! lines and 1-based columns counted in characters, as the reference tool
//! reports them. A table's position is the position of its header (`[` or
//! `[[`), an inline table's position is its `{`.

use std::ops::Range;

use toml_edit::{ImDocument, Item, Value};

/// 1-based line and column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

/// Start and end (exclusive) of a construct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: Pos,
    pub end: Pos,
}

/// Kind of a date or time value (only needed for messages).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateKind {
    Date,
    Time,
    DateTime,
}

/// The payload of a node.
#[derive(Debug, Clone, PartialEq)]
pub enum Data {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Date(DateKind),
    Array(Vec<Node>),
    Table(Table),
}

/// A value with its position.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub span: Span,
    pub data: Data,
}

/// A table: its header position and its entries in document order.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub span: Span,
    pub entries: Vec<Entry>,
}

/// One `key = value` pair.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub key: String,
    pub key_span: Span,
    pub value: Node,
}

/// A syntax error with the position where it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub pos: Pos,
}

impl Node {
    /// The string value, if this is a string.
    pub fn as_str(&self) -> Option<&str> {
        match &self.data {
            Data::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The table, if this is a table.
    pub fn as_table(&self) -> Option<&Table> {
        match &self.data {
            Data::Table(t) => Some(t),
            _ => None,
        }
    }

    /// The elements, if this is an array (including arrays of tables).
    pub fn as_array(&self) -> Option<&[Node]> {
        match &self.data {
            Data::Array(a) => Some(a),
            _ => None,
        }
    }

    /// The boolean value, if this is a boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match self.data {
            Data::Bool(b) => Some(b),
            _ => None,
        }
    }

    /// The integer value, if this is an integer.
    pub fn as_i64(&self) -> Option<i64> {
        match self.data {
            Data::Int(i) => Some(i),
            _ => None,
        }
    }

    /// The number as a float (integers and floats), like `value<double>()`.
    pub fn as_f64(&self) -> Option<f64> {
        match self.data {
            Data::Int(i) => Some(i as f64),
            Data::Float(f) => Some(f),
            _ => None,
        }
    }

    /// True for strings.
    pub fn is_string(&self) -> bool {
        matches!(self.data, Data::Str(_))
    }

    /// True for integers.
    pub fn is_integer(&self) -> bool {
        matches!(self.data, Data::Int(_))
    }

    /// True for floats.
    pub fn is_float(&self) -> bool {
        matches!(self.data, Data::Float(_))
    }

    /// True for integers and floats.
    pub fn is_number(&self) -> bool {
        self.is_integer() || self.is_float()
    }

    /// True for booleans.
    pub fn is_bool(&self) -> bool {
        matches!(self.data, Data::Bool(_))
    }

    /// True for tables.
    pub fn is_table(&self) -> bool {
        matches!(self.data, Data::Table(_))
    }

    /// True for arrays.
    pub fn is_array(&self) -> bool {
        matches!(self.data, Data::Array(_))
    }

    /// Name of the type in messages ("a string", "an integer", ...).
    pub fn type_name(&self) -> &'static str {
        match self.data {
            Data::Str(_) => "a string",
            Data::Int(_) => "an integer",
            Data::Float(_) => "a float",
            Data::Bool(_) => "a boolean",
            Data::Table(_) => "a table",
            Data::Array(_) => "an array",
            Data::Date(DateKind::Date) => "a date",
            Data::Date(DateKind::Time) => "a time",
            Data::Date(DateKind::DateTime) => "a date-time",
        }
    }
}

impl Table {
    /// The node of a key.
    pub fn get(&self, key: &str) -> Option<&Node> {
        self.entries.iter().find(|e| e.key == key).map(|e| &e.value)
    }

    /// The entry of a key.
    pub fn entry(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key == key)
    }

    /// True if the key exists.
    pub fn contains(&self, key: &str) -> bool {
        self.entries.iter().any(|e| e.key == key)
    }
}

/// Maps byte offsets to line and column.
struct LineIndex<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> LineIndex<'a> {
    fn new(text: &'a str) -> Self {
        let mut starts = vec![0usize];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                starts.push(i + 1);
            }
        }
        LineIndex { text, starts }
    }

    fn pos(&self, offset: usize) -> Pos {
        let offset = offset.min(self.text.len());
        let idx = match self.starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let line_start = self.starts[idx];
        let col = self
            .text
            .get(line_start..offset)
            .map_or(0, |s| s.chars().count())
            + 1;
        Pos { line: idx + 1, col }
    }

    fn span(&self, range: Option<Range<usize>>) -> Span {
        match range {
            Some(r) => Span {
                start: self.pos(r.start),
                end: self.pos(r.end),
            },
            None => {
                let p = Pos { line: 1, col: 1 };
                Span { start: p, end: p }
            }
        }
    }

    fn table(&self, t: &toml_edit::Table) -> Table {
        let entries = t
            .iter()
            .filter_map(|(key, item)| {
                let value = self.item(item)?;
                Some(Entry {
                    key: key.to_string(),
                    key_span: self.span(t.key(key).and_then(|k| k.span())),
                    value,
                })
            })
            .collect();
        Table {
            span: self.span(t.span()),
            entries,
        }
    }

    fn inline_table(&self, t: &toml_edit::InlineTable) -> Table {
        let entries = t
            .iter()
            .map(|(key, value)| Entry {
                key: key.to_string(),
                key_span: self.span(t.key(key).and_then(|k| k.span())),
                value: self.value(value),
            })
            .collect();
        Table {
            span: self.span(t.span()),
            entries,
        }
    }

    fn item(&self, item: &Item) -> Option<Node> {
        match item {
            Item::None => None,
            Item::Value(v) => Some(self.value(v)),
            Item::Table(t) => Some(Node {
                span: self.span(t.span()),
                data: Data::Table(self.table(t)),
            }),
            Item::ArrayOfTables(a) => {
                let elems: Vec<Node> = a
                    .iter()
                    .map(|t| Node {
                        span: self.span(t.span()),
                        data: Data::Table(self.table(t)),
                    })
                    .collect();
                Some(Node {
                    span: self.span(a.span()),
                    data: Data::Array(elems),
                })
            }
        }
    }

    fn value(&self, v: &Value) -> Node {
        let span = self.span(v.span());
        let data = match v {
            Value::String(f) => Data::Str(f.value().clone()),
            Value::Integer(f) => Data::Int(*f.value()),
            Value::Float(f) => Data::Float(*f.value()),
            Value::Boolean(f) => Data::Bool(*f.value()),
            Value::Datetime(f) => {
                let d = f.value();
                Data::Date(match (d.date.is_some(), d.time.is_some()) {
                    (true, false) => DateKind::Date,
                    (false, true) => DateKind::Time,
                    _ => DateKind::DateTime,
                })
            }
            Value::Array(a) => Data::Array(a.iter().map(|e| self.value(e)).collect()),
            Value::InlineTable(t) => Data::Table(self.inline_table(t)),
        };
        Node { span, data }
    }
}

/// Parses a TOML document into an owned tree.
pub fn parse(text: &str) -> Result<Table, ParseError> {
    let index = LineIndex::new(text);
    match ImDocument::parse(text) {
        Ok(doc) => {
            let mut root = index.table(doc.as_table());
            // The document itself starts at the top of the file.
            root.span.start = Pos { line: 1, col: 1 };
            Ok(root)
        }
        Err(e) => {
            let mut offset = e.span().map_or(0, |r| r.start);
            // An invalid escape is reported at its backslash.
            if e.message().starts_with("invalid escape")
                || e.message().starts_with("invalid unicode")
            {
                if let Some(i) = text[..offset.min(text.len())].rfind('\\') {
                    offset = i;
                }
            }
            // At the end of the file, report the end of the last line instead.
            if offset >= text.len() {
                offset = text.len();
                while offset > 0 && matches!(text.as_bytes()[offset - 1], b'\n' | b'\r') {
                    offset -= 1;
                }
            }
            let message = syntax_message(e.message(), text, offset);
            Err(ParseError {
                message,
                pos: index.pos(offset),
            })
        }
    }
}

/// The message of a syntax error. An unterminated string at a line break keeps
/// the wording of the reference tool (it is pinned by an existing fixture);
/// all other messages are rewritten by [`describe`].
fn syntax_message(message: &str, text: &str, offset: usize) -> String {
    let at_control = text
        .get(offset..)
        .and_then(|s| s.chars().next())
        .is_some_and(|c| (c as u32) < 0x20 && c != '\t' || c as u32 == 0x7f);
    if message == "invalid basic string" && at_control {
        return "TOML syntax error: Error while parsing string: unescaped control characters other than TAB \
                (U+0009) are explicitly prohibited"
            .to_string();
    }
    format!("TOML syntax error: {}", describe(message, text, offset))
}

/// What is at the error position, in words a reader understands.
fn found_at(text: &str, offset: usize) -> String {
    match text.get(offset..).and_then(|s| s.chars().next()) {
        None => "the end of the file".to_string(),
        Some('\n') | Some('\r') => "the end of the line".to_string(),
        Some(c) if (c as u32) < 0x20 || c as u32 == 0x7f => {
            format!("the control character U+{:04X}", c as u32)
        }
        Some(c) => format!("`{c}`"),
    }
}

/// The text of the line that contains `offset`, without the line break.
fn line_at(text: &str, offset: usize) -> &str {
    let start = text[..offset.min(text.len())]
        .rfind('\n')
        .map_or(0, |i| i + 1);
    let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
    text[start..end].trim_end_matches('\r')
}

/// The last non-blank character before `offset` on the same line.
fn previous_char(text: &str, offset: usize) -> Option<char> {
    let before = &text[..offset.min(text.len())];
    before.trim_end_matches([' ', '\t']).chars().next_back()
}

/// A short, precise description of a syntax error. `message` is the first
/// line of the `toml_edit` message, which names the construct that failed.
fn describe(message: &str, text: &str, offset: usize) -> String {
    let first = message.lines().next().unwrap_or("").trim();
    let found = found_at(text, offset);
    let line = line_at(text, offset).trim();
    let at_eol = matches!(
        text.get(offset..).and_then(|s| s.chars().next()),
        None | Some('\n') | Some('\r')
    );
    let prev = previous_char(text, offset);

    if first.starts_with("invalid basic string") || first.starts_with("invalid literal string") {
        if matches!(text.get(offset..), None | Some("")) {
            return "the string is not closed: add the closing quote".to_string();
        }
        if at_eol {
            return "the string is not closed on this line: add the closing quote before the end of the line"
                .to_string();
        }
        return format!("{found} is not allowed inside a string");
    }
    if first.starts_with("invalid escape sequence") {
        // `offset` is the backslash of the escape (see `parse`).
        let escape = text.get(offset + 1..).and_then(|s| s.chars().next());
        let shown = escape.map_or_else(|| found.clone(), |c| format!("`\\{c}`"));
        return format!(
            "unknown escape sequence {shown} in a string; valid escapes are \\b \\t \\n \\f \\r \\\" \\\\ \\uXXXX \\UXXXXXXXX"
        );
    }
    if first.starts_with("invalid unicode 4-digit") {
        return "invalid \\u escape: expected 4 hexadecimal digits after \\u".to_string();
    }
    if first.starts_with("invalid unicode 8-digit") {
        return "invalid \\U escape: expected 8 hexadecimal digits after \\U".to_string();
    }
    if first.starts_with("duplicate key") {
        let key = first.split('`').nth(1).unwrap_or("");
        return format!(
            "key `{key}` is defined more than once in this table: each key may be set only once"
        );
    }
    if first.starts_with("invalid table header") && message.contains("duplicate key") {
        return format!(
            "table `{line}` is defined more than once: each table header may be used only once"
        );
    }
    if first.starts_with("invalid table header") && message.contains("expected `.`, `]`") {
        return format!(
            "the table header is not closed: expected `]` after the table name, found {found}"
        );
    }
    if first.starts_with("invalid table header") {
        return format!(
            "{found} is not allowed after the table header `{line}`: only a comment may follow it"
        );
    }
    if first.starts_with("invalid key") {
        if line.starts_with('[') && line.get(1..).is_some_and(|r| r.starts_with(']')) {
            return "the table name is empty: write a name between the brackets, for example [name]".to_string();
        }
        if found == "`=`" {
            return "a line must start with a key, but this line starts with `=`".to_string();
        }
        return format!(
            "invalid key, found {found}: keys may contain only letters, digits, `_` and `-`; quote other keys"
        );
    }
    if first.starts_with("expected `.`, `=`") {
        return format!("expected `=` after the key, found {found}");
    }
    if first.starts_with("invalid array") {
        if at_eol {
            return format!("the array is not closed: expected `]`, found {found}");
        }
        return format!("expected `,` or `]` between array values, found {found}");
    }
    if first.starts_with("invalid inline table") {
        let rest = text.get(offset..).unwrap_or("");
        let trailing =
            rest.starts_with(',') && rest[1..].trim_start_matches([' ', '\t']).starts_with('}');
        if prev == Some(',') || trailing {
            return "a trailing comma is not allowed in an inline table: remove the `,` before `}`"
                .to_string();
        }
        if at_eol {
            return "the inline table is not closed: expected `}` on the same line".to_string();
        }
        return format!("expected `,` or `}}` in the inline table, found {found}");
    }
    if first.starts_with("invalid floating-point") || first.starts_with("invalid integer") {
        if prev == Some('.') {
            return "invalid number: a decimal point must be followed by digits".to_string();
        }
        return format!("invalid number, found {found}");
    }
    if first.starts_with("invalid date") || first.starts_with("invalid time") {
        return "invalid date or time: a value is out of range (month 01-12, day 01-31, hour 00-23, \
                minute and second 00-59)"
            .to_string();
    }
    if first.starts_with("invalid string") || first.starts_with("invalid value") {
        if at_eol && prev == Some('=') {
            return "missing value after `=`: write a value such as \"text\", 1, true or [1, 2]"
                .to_string();
        }
        let word: String = text[offset.min(text.len())..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if !word.is_empty() {
            let hint = match crate::util::suggest(&word, &["true", "false"]) {
                s if !s.is_empty() => format!("; did you mean `{s}`?"),
                _ => String::new(),
            };
            return format!(
                "invalid value `{word}`: a value must be a string (\"...\"), a number, true or false, a date, an array or an inline table{hint}"
            );
        }
        return format!(
            "invalid value, found {found}: a value must be a string (\"...\"), a number, true or false, a date, an array or an inline table"
        );
    }
    if first.starts_with("expected newline") {
        let c = text.get(offset..).and_then(|s| s.chars().next());
        if c.is_some_and(|c| c.is_ascii_digit()) && prev == Some('0') {
            return "leading zeros are not allowed in numbers: remove them".to_string();
        }
        return format!(
            "{found} is not allowed after the value: a value must be followed by the end of the line or a comment"
        );
    }
    if first.is_empty() {
        if prev == Some('=') {
            return "missing value after `=`: write a value such as \"text\", 1, true or [1, 2]"
                .to_string();
        }
        return "unexpected end of the file".to_string();
    }
    first.to_string()
}

/// Parses TOML given as bytes. Invalid UTF-8 is reported at the first bad
/// byte, with its line and column.
pub fn parse_bytes(bytes: &[u8]) -> Result<Table, ParseError> {
    match std::str::from_utf8(bytes) {
        Ok(text) => parse(text),
        Err(e) => {
            let valid = &bytes[..e.valid_up_to()];
            let prefix = std::str::from_utf8(valid).unwrap_or("");
            let line = prefix.matches('\n').count() + 1;
            let col = prefix.rsplit('\n').next().map_or(0, |s| s.chars().count()) + 1;
            let byte = bytes.get(e.valid_up_to()).copied().unwrap_or(0);
            Err(ParseError {
                message: format!(
                    "TOML syntax error: the file is not valid UTF-8: byte 0x{byte:02X} is not part of a UTF-8 character; save TOML files as UTF-8"
                ),
                pos: Pos { line, col },
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: usize, col: usize) -> Pos {
        Pos { line, col }
    }

    fn syntax(text: &str) -> (Pos, String) {
        let e = parse(text).expect_err("broken document");
        let message = e.message.strip_prefix("TOML syntax error: ");
        (e.pos, message.expect("prefix").to_string())
    }

    // The corpus of `lohuwika-libcheck/tests/toml_errors.rs` holds the other messages.
    #[test]
    fn a_long_unicode_escape_without_eight_digits_is_reported_at_its_backslash() {
        assert_eq!(
            syntax("a = \"\\U12\""),
            (
                at(1, 6),
                "invalid \\U escape: expected 8 hexadecimal digits after \\U".into()
            )
        );
    }

    #[test]
    fn a_missing_comma_in_an_inline_table_names_what_was_found() {
        // `c` is the 13th character.
        assert_eq!(
            syntax("a = { b = 1 c = 2 }"),
            (
                at(1, 13),
                "expected `,` or `}` in the inline table, found `c`".into()
            )
        );
    }

    #[test]
    fn an_error_at_the_end_of_the_file_is_placed_after_the_last_line_with_text() {
        for text in ["a = [1, 2", "a = [1, 2\n\n", "a = [1, 2\r\n"] {
            let (pos, message) = syntax(text);
            assert_eq!(pos, at(1, 10), "{text:?}");
            assert!(message.starts_with("the array is not closed"), "{message}");
        }
    }

    #[test]
    fn columns_count_characters_not_bytes() {
        // "é" takes two bytes: the second value starts at character 16.
        let t = parse("a = { b = \"é\", c = 1 }\r\n").expect("valid");
        let inner = t.get("a").and_then(Node::as_table).expect("table");
        let c = inner.entry("c").expect("entry");
        assert_eq!(
            (c.key_span.start, c.value.span.start),
            (at(1, 16), at(1, 20))
        );
        assert_eq!(syntax("a = \"é\" x").0, at(1, 9));
    }

    #[test]
    fn every_element_of_an_array_of_tables_has_the_position_of_its_header() {
        let t = parse("[[x]]\na = 1\n\n[[x]]\n").expect("valid");
        let elements = t.get("x").and_then(Node::as_array).expect("array");
        let starts: Vec<Pos> = elements.iter().map(|n| n.span.start).collect();
        assert_eq!(starts, [at(1, 1), at(4, 1)]);
    }

    #[test]
    fn dates_and_times_are_no_strings_or_numbers() {
        let t = parse("d = 1979-05-27\nt = 07:32:00\ndt = 1979-05-27T07:32:00\n").expect("valid");
        for (key, name) in [("d", "a date"), ("t", "a time"), ("dt", "a date-time")] {
            let n = t.get(key).expect("key");
            assert_eq!(n.type_name(), name);
            assert!(
                !n.is_string() && !n.is_number() && n.as_f64().is_none(),
                "{key}"
            );
        }
    }

    #[test]
    fn bytes_that_are_not_utf8_are_placed_by_line_and_character() {
        // Line 2: a, space, =, space, quote, é: the bad byte is character 7.
        let mut bytes = b"x = 1\na = \"\xc3\xa9".to_vec();
        bytes.extend_from_slice(b"\xfc\"\n");
        let e = parse_bytes(&bytes).expect_err("bad byte");
        assert_eq!(e.pos, at(2, 7));
        assert_eq!(
            e.message,
            "TOML syntax error: the file is not valid UTF-8: byte 0xFC is not part of a \
             UTF-8 character; save TOML files as UTF-8"
        );
        assert!(parse_bytes(&bytes[..6]).is_ok());
    }
}
