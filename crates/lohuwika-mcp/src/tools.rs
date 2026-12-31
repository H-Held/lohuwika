// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool definitions: permission level, needed components, arguments and their check.

use crate::error::McpError;
use crate::server::Context;
use serde_json::{json, Map, Value};
use std::fmt;
use std::sync::Arc;

/// Permission level of a tool. A session has a set of levels (`--allow`); a tool runs
/// only when its level is in that set. Levels do not include each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Read designs and status.
    Read,
    /// Run simulations.
    Simulate,
    /// Change designs.
    Edit,
    /// Git actions.
    Git,
}

impl Level {
    /// All levels in order.
    pub const ALL: [Level; 4] = [Level::Read, Level::Simulate, Level::Edit, Level::Git];

    /// Name as in `--allow`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Read => "read",
            Level::Simulate => "simulate",
            Level::Edit => "edit",
            Level::Git => "git",
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Levels of a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Levels(Vec<Level>);

impl Levels {
    /// Parse `--allow` (`read,simulate`). Order and repeats do not matter.
    ///
    /// # Errors
    /// `unknown permission level '<x>': use read, simulate, edit or git`, or
    /// `--allow needs at least one level` for an empty list.
    ///
    /// ```
    /// use lohuwika_mcp::tools::Levels;
    /// assert_eq!(Levels::parse("simulate,read").unwrap().to_string(), "read,simulate");
    /// assert_eq!(
    ///     Levels::parse("read,admin").unwrap_err(),
    ///     "unknown permission level 'admin': use read, simulate, edit or git"
    /// );
    /// ```
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut v = Vec::new();
        for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let l = Level::ALL
                .into_iter()
                .find(|l| l.as_str() == part)
                .ok_or_else(|| {
                    format!("unknown permission level '{part}': use read, simulate, edit or git")
                })?;
            if !v.contains(&l) {
                v.push(l);
            }
        }
        if v.is_empty() {
            return Err("--allow needs at least one level".into());
        }
        v.sort();
        Ok(Self(v))
    }

    /// Default of a session: `read` only.
    #[must_use]
    pub fn default_read() -> Self {
        Self(vec![Level::Read])
    }

    /// Whether `l` is allowed.
    #[must_use]
    pub fn allows(&self, l: Level) -> bool {
        self.0.contains(&l)
    }

    /// The levels in order.
    #[must_use]
    pub fn list(&self) -> &[Level] {
        &self.0
    }
}

impl fmt::Display for Levels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.0.iter().map(|l| l.as_str()).collect();
        f.write_str(&names.join(","))
    }
}

/// A peer program a tool needs. Without it the tool answers with the peer's problem;
/// tools that do not need it stay usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Component {
    /// A running, supported KiCad.
    Kicad,
    /// A compatible `lohuwika` binary.
    Lohuwika,
}

/// JSON type of an argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// String.
    Str,
    /// Integer.
    Int,
    /// Number.
    Num,
    /// Boolean.
    Bool,
    /// List of strings.
    StrList,
    /// Object.
    Object,
    /// List of objects (LoHuWiKa#114).
    Objects,
    /// String or object (LoHuWiKa#114).
    TextOrObject,
    /// List of points `[[x, y], ...]` (numbers; LoHuWiKa#022).
    Points,
}

impl Kind {
    fn schema(self) -> Value {
        match self {
            Kind::Str => json!({"type": "string"}),
            Kind::Int => json!({"type": "integer"}),
            Kind::Num => json!({"type": "number"}),
            Kind::Bool => json!({"type": "boolean"}),
            Kind::StrList => json!({"type": "array", "items": {"type": "string"}}),
            Kind::Object => json!({"type": "object"}),
            Kind::Objects => json!({"type": "array", "items": {"type": "object"}}),
            Kind::TextOrObject => json!({"type": ["string", "object"]}),
            Kind::Points => json!({
                "type": "array",
                "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
            }),
        }
    }

    fn accepts(self, v: &Value) -> bool {
        match self {
            Kind::Str => v.is_string(),
            Kind::Int => v.is_i64() || v.is_u64(),
            Kind::Num => v.is_number(),
            Kind::Bool => v.is_boolean(),
            Kind::StrList => v.as_array().is_some_and(|a| a.iter().all(Value::is_string)),
            Kind::Object => v.is_object(),
            Kind::Objects => v.as_array().is_some_and(|a| a.iter().all(Value::is_object)),
            Kind::TextOrObject => v.is_string() || v.is_object(),
            Kind::Points => v.as_array().is_some_and(|a| {
                a.iter().all(|p| {
                    p.as_array()
                        .is_some_and(|xy| xy.len() == 2 && xy.iter().all(Value::is_number))
                })
            }),
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Kind::Str => "a string",
            Kind::Int => "an integer",
            Kind::Num => "a number",
            Kind::Bool => "a boolean",
            Kind::StrList => "a list of strings",
            Kind::Object => "an object",
            Kind::Objects => "a list of objects",
            Kind::TextOrObject => "a string or an object",
            Kind::Points => "a list of [x, y] points",
        }
    }
}

/// One argument of a tool.
#[derive(Debug, Clone)]
pub struct Param {
    /// Name.
    pub name: &'static str,
    /// JSON type.
    pub kind: Kind,
    /// Must be given.
    pub required: bool,
    /// Text for the client.
    pub description: &'static str,
}

/// Key of an answer made by [`verbatim`].
const VERBATIM_KEY: &str = "$verbatim_json";

/// Answer whose `content` text is `text` byte for byte and whose `structuredContent` is
/// `text` parsed (LoHuWiKa#042: the JSON of `lohuwika layout --json` unchanged).
///
/// # Errors
/// `internal_error` when `text` is not a JSON object.
pub fn verbatim(text: String) -> Result<Value, McpError> {
    if !serde_json::from_str::<Value>(&text).is_ok_and(|v| v.is_object()) {
        return Err(McpError::internal(
            "internal error: answer is not a JSON object",
        ));
    }
    Ok(json!({ VERBATIM_KEY: text }))
}

/// Text and value of a tool answer: the text of [`verbatim`], else the compact JSON.
#[must_use]
pub fn split_verbatim(v: &Value) -> (String, Value) {
    if let Some(Value::String(text)) = v
        .get(VERBATIM_KEY)
        .filter(|_| v.as_object().is_some_and(|m| m.len() == 1))
    {
        if let Ok(parsed) = serde_json::from_str::<Value>(text) {
            return (text.clone(), parsed);
        }
    }
    (v.to_string(), v.clone())
}

/// Key of the images of an answer made by [`with_images`].
const IMAGES_KEY: &str = "$png_images";

/// Answer `v` (an object) with PNG images: MCP content of the type `image` after the text
/// (LoHuWiKa#023). Neither the text nor `structuredContent` has the images.
#[must_use]
pub fn with_images(mut v: Value, images: &[Vec<u8>]) -> Value {
    let list: Vec<Value> = images.iter().map(|i| base64(i).into()).collect();
    if let Some(o) = v.as_object_mut() {
        o.insert(IMAGES_KEY.to_owned(), list.into());
    }
    v
}

/// The answer without its images, and the images as MCP content.
#[must_use]
pub fn split_images(v: &Value) -> (Value, Vec<Value>) {
    let mut v = v.clone();
    let images = v.as_object_mut().and_then(|o| o.remove(IMAGES_KEY));
    let content = |data: Value| json!({"type": "image", "data": data, "mimeType": "image/png"});
    let images = match images {
        Some(Value::Array(list)) => list.into_iter().map(content).collect(),
        _ => Vec::new(),
    };
    (v, images)
}

/// RFC 4648, section 4.
fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let at = |k: usize| u32::from(three.get(k).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for k in 0..4 {
            let sign = SIGNS[(bits >> (18 - 6 * k)) as usize & 63];
            out.push(if k > three.len() {
                '='
            } else {
                char::from(sign)
            });
        }
    }
    out
}

/// Handler of a tool: gets the checked arguments.
pub type Handler =
    Arc<dyn Fn(&Context, &Map<String, Value>) -> Result<Value, McpError> + Send + Sync>;

/// One MCP tool.
#[derive(Clone)]
pub struct Tool {
    /// Name.
    pub name: &'static str,
    /// Text for the client.
    pub description: &'static str,
    /// Needed permission level.
    pub level: Level,
    /// Needed peers.
    pub needs: &'static [Component],
    /// Arguments.
    pub params: Vec<Param>,
    /// Implementation.
    pub handler: Handler,
}

impl fmt::Debug for Tool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tool")
            .field("name", &self.name)
            .field("level", &self.level)
            .finish_non_exhaustive()
    }
}

impl Tool {
    /// Entry of `tools/list`.
    #[must_use]
    pub fn describe(&self) -> Value {
        let mut props = Map::new();
        let mut required = Vec::new();
        for p in &self.params {
            let mut s = p.kind.schema();
            s["description"] = Value::from(p.description);
            props.insert(p.name.to_owned(), s);
            if p.required {
                required.push(Value::from(p.name));
            }
        }
        json!({
            "name": self.name,
            "description": format!("{} Permission level: {}.", self.description, self.level),
            "inputSchema": {
                "type": "object",
                "properties": props,
                "required": required,
                "additionalProperties": false,
            },
            "annotations": {"readOnlyHint": self.level == Level::Read},
        })
    }

    /// Check arguments: unknown names (in sorted order) first, then each parameter in its
    /// order: missing, wrong type.
    ///
    /// # Errors
    /// `invalid_params` with `unknown argument '<a>'`, `missing argument '<a>'` or
    /// `argument '<a>' must be <type>`.
    pub fn check_args(&self, args: &Map<String, Value>) -> Result<(), McpError> {
        let mut unknown: Vec<&String> = args
            .keys()
            .filter(|k| !self.params.iter().any(|p| p.name == k.as_str()))
            .collect();
        unknown.sort();
        if let Some(k) = unknown.first() {
            return Err(McpError::invalid_params(format!("unknown argument '{k}'")));
        }
        for p in &self.params {
            match args.get(p.name) {
                None if p.required => {
                    return Err(McpError::invalid_params(format!(
                        "missing argument '{}'",
                        p.name
                    )))
                }
                Some(v) if !p.kind.accepts(v) => {
                    return Err(McpError::invalid_params(format!(
                        "argument '{}' must be {}",
                        p.name,
                        p.kind.noun()
                    )))
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Test vectors of RFC 4648, section 10.
    #[test]
    fn base64_of_the_rfc() {
        for (text, want) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(text.as_bytes()), want);
        }
        assert_eq!(base64(&[0xfb, 0xff, 0xfe]), "+//+");
    }

    #[test]
    fn images_are_not_in_the_text() {
        let v = with_images(json!({"a": 1}), &[b"foo".to_vec()]);
        let (v, images) = split_images(&v);
        assert_eq!(v, json!({"a": 1}));
        let want = json!([{"type": "image", "data": "Zm9v", "mimeType": "image/png"}]);
        assert_eq!(Value::from(images), want);
        assert_eq!(split_images(&json!([1])), (json!([1]), Vec::new()));
    }

    fn tool() -> Tool {
        Tool {
            name: "t",
            description: "Test.",
            level: Level::Read,
            needs: &[],
            params: vec![
                Param {
                    name: "sheet",
                    kind: Kind::Str,
                    required: true,
                    description: "Sheet.",
                },
                Param {
                    name: "scale",
                    kind: Kind::Num,
                    required: false,
                    description: "Scale.",
                },
                Param {
                    name: "layers",
                    kind: Kind::StrList,
                    required: false,
                    description: "Layers.",
                },
            ],
            handler: Arc::new(|_, _| Ok(Value::Null)),
        }
    }

    fn args(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn valid_arguments_pass() {
        let t = tool();
        assert_eq!(t.check_args(&args(json!({"sheet": "/"}))), Ok(()));
        assert_eq!(
            t.check_args(&args(json!({"sheet": "/", "scale": 2, "layers": ["F.Cu"]}))),
            Ok(())
        );
    }

    #[test]
    fn invalid_arguments_name_the_argument() {
        let t = tool();
        let e = |v| t.check_args(&args(v)).unwrap_err();
        assert_eq!(e(json!({})).message, "missing argument 'sheet'");
        assert_eq!(e(json!({})).code, -32602);
        assert_eq!(
            e(json!({"sheet": 1})).message,
            "argument 'sheet' must be a string"
        );
        assert_eq!(
            e(json!({"sheet": "/", "layers": [1]})).message,
            "argument 'layers' must be a list of strings"
        );
        assert_eq!(
            e(json!({"sheet": "/", "zz": 1, "aa": 2})).message,
            "unknown argument 'aa'"
        );
    }

    #[test]
    fn points_argument() {
        let p = Kind::Points;
        assert!(p.accepts(&json!([[1, 2.5], [3, 4]])));
        assert!(p.accepts(&json!([])));
        for bad in [
            json!([[1]]),
            json!([[1, 2, 3]]),
            json!([["a", 1]]),
            json!([1, 2]),
        ] {
            assert!(!p.accepts(&bad), "{bad}");
        }
        assert_eq!(p.noun(), "a list of [x, y] points");
    }

    #[test]
    fn schema_lists_required_arguments() {
        let d = tool().describe();
        assert_eq!(d["inputSchema"]["required"], json!(["sheet"]));
        assert_eq!(d["inputSchema"]["additionalProperties"], json!(false));
        assert_eq!(d["description"], "Test. Permission level: read.");
    }

    #[test]
    fn verbatim_answer_keeps_the_text() {
        let text = "{\n  \"a\": 1.0000\n}\n".to_owned();
        let (t, v) = split_verbatim(&verbatim(text.clone()).unwrap());
        assert_eq!((t, v), (text, json!({"a": 1.0})));
        // Any other answer: compact JSON.
        let plain = json!({"$verbatim_json": "{}", "b": 1});
        assert_eq!(split_verbatim(&plain).0, plain.to_string());
        assert_eq!(
            verbatim("[1]".into()).unwrap_err().message,
            "internal error: answer is not a JSON object"
        );
    }

    #[test]
    fn levels() {
        let l = Levels::parse("git, edit,read,edit").unwrap();
        assert_eq!(l.to_string(), "read,edit,git");
        assert!(l.allows(Level::Edit) && !l.allows(Level::Simulate));
        assert_eq!(
            Levels::parse(" , ").unwrap_err(),
            "--allow needs at least one level"
        );
        assert_eq!(Levels::default_read().to_string(), "read");
    }
}
