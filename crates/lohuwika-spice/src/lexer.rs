// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Logical lines, comments, continuation lines, token splitting and assignment lists.
//!
//! Port of `engine/src/io/spice_lexer.cpp` (the line-level part).

/// Position of a logical line.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct SourceLoc {
    /// File path as opened.
    pub file: String,
    /// 1-based physical line of the first part of the logical line.
    pub line: usize,
    /// 1-based column (characters) where the logical line starts in that physical line.
    pub col: usize,
}

/// Logical line after joining continuations and removing comments.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Line {
    /// Where the line starts.
    pub loc: SourceLoc,
    /// Lower-case text.
    pub text: String,
    /// Original text (case kept; include and library paths need it).
    pub orig: String,
}

/// ASCII lower-case copy.
pub(crate) fn lower(s: &str) -> String {
    s.to_ascii_lowercase()
}

/// True for the characters the C++ `isspace` accepts.
pub(crate) fn is_c_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c')
}

/// Trim C `isspace` characters from both ends.
pub(crate) fn trim(s: &str) -> &str {
    s.trim_matches(is_c_space)
}

fn is_space(c: u8) -> bool {
    is_c_space(char::from(c))
}

/// First whitespace-separated word of `s`, lower case.
pub(crate) fn first_word(s: &str) -> String {
    let t = trim(s);
    let end = t.find(|c: char| c.is_ascii_whitespace()).unwrap_or(t.len());
    lower(&t[..end])
}

/// Remove comments: `;` anywhere outside quotes and braces, and `$` at the start or after
/// white space.
pub(crate) fn strip_comment(s: &str) -> &str {
    let b = s.as_bytes();
    let mut quote = false;
    let mut brace: i32 = 0;
    for (i, &c) in b.iter().enumerate() {
        if c == b'\'' && brace == 0 {
            quote = !quote;
        } else if c == b'{' {
            brace += 1;
        } else if c == b'}' && brace > 0 {
            brace -= 1;
        }
        if quote || brace > 0 {
            continue;
        }
        if c == b';' {
            return &s[..i];
        }
        if c == b'$' && (i == 0 || is_space(b[i - 1])) {
            return &s[..i];
        }
    }
    s
}

/// Physical lines of a text; a trailing `\r` is removed and an empty last piece is dropped.
fn split_physical(content: &str) -> Vec<&str> {
    let mut r: Vec<&str> = content
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    if r.last().is_some_and(|l| l.is_empty()) {
        r.pop();
    }
    r
}

/// Join continuation lines (`+`) and drop comments and blank lines. With `title`, the
/// first physical line is the title and is returned separately.
pub(crate) fn logical_lines(
    content: &str,
    file: &str,
    title: bool,
    title_out: Option<&mut String>,
) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let phys = split_physical(content);
    let mut start = 0;
    if title && !phys.is_empty() {
        if let Some(t) = title_out {
            *t = trim(phys[0]).to_owned();
        }
        start = 1;
    }
    for (k, raw) in phys.iter().enumerate().skip(start) {
        let mut s: &str = raw;
        // A UTF-8 byte order mark at the very start of a file. (As in the reference, the
        // first line is only checked when it is not the title.)
        if k == 0 {
            s = s.strip_prefix('\u{feff}').unwrap_or(s);
        }
        let t = trim(s);
        if t.is_empty() || t.starts_with('*') {
            continue;
        }
        let next = t.strip_prefix('+');
        let body = trim(strip_comment(next.unwrap_or(t)));
        if body.is_empty() {
            continue;
        }
        // A continuation without a preceding line is kept as its own line.
        if let (Some(_), Some(last)) = (next, out.last_mut()) {
            last.orig.push(' ');
            last.orig.push_str(body);
            continue;
        }
        out.push(Line {
            loc: SourceLoc {
                file: file.to_owned(),
                line: k + 1,
                col: start_col(raw, body),
            },
            text: String::new(),
            orig: body.to_owned(),
        });
    }
    for l in &mut out {
        l.text = lower(&l.orig);
    }
    out
}

/// 1-based column of `part`, a slice of the physical line `raw`.
fn start_col(raw: &str, part: &str) -> usize {
    let offset = (part.as_ptr() as usize).saturating_sub(raw.as_ptr() as usize);
    raw.get(..offset).map_or(1, |s| s.chars().count() + 1)
}

/// Path argument of `.include` or `.lib` from the original text (quotes removed) and the
/// remaining text after it.
pub(crate) fn path_argument(orig: &str) -> (String, String) {
    let b = orig.as_bytes();
    let mut i = 0;
    while i < b.len() && !is_space(b[i]) {
        i += 1; // the command word
    }
    while i < b.len() && is_space(b[i]) {
        i += 1;
    }
    let p;
    if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
        let q = b[i];
        match orig[i + 1..].find(q as char) {
            Some(rel) => {
                p = orig[i + 1..i + 1 + rel].to_owned();
                i = i + 1 + rel + 1;
            }
            None => {
                p = orig[i + 1..].to_owned();
                i = b.len();
            }
        }
    } else {
        let begin = i;
        while i < b.len() && !is_space(b[i]) {
            i += 1;
        }
        p = orig[begin..i].to_owned();
    }
    (p, trim(&orig[i.min(orig.len())..]).to_owned())
}

/// Split a line into tokens. White space and `,` separate tokens; `(`, `)` and `=` are
/// tokens of their own; `{...}` and `'...'` are single tokens (balanced; an unclosed
/// group runs to the end of the text).
///
/// ```
/// use lohuwika_spice::lexer::tokenize_line;
/// assert_eq!(tokenize_line("r1 a b {2*x}, 1k"), vec!["r1", "a", "b", "{2*x}", "1k"]);
/// assert_eq!(tokenize_line("v(a)=1"), vec!["v", "(", "a", ")", "=", "1"]);
/// ```
pub fn tokenize_line(text: &str) -> Vec<String> {
    let b = text.as_bytes();
    let mut out: Vec<String> = Vec::new();
    // Start of the plain token being collected, if any (byte index into `text`).
    let mut start: Option<usize> = None;
    let flush = |start: &mut Option<usize>, end: usize, out: &mut Vec<String>| {
        if let Some(s) = start.take() {
            out.push(text[s..end].to_owned());
        }
    };
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if is_space(c) || c == b',' {
            flush(&mut start, i, &mut out);
        } else if c == b'(' || c == b')' || c == b'=' {
            flush(&mut start, i, &mut out);
            out.push((c as char).to_string());
        } else if c == b'{' {
            flush(&mut start, i, &mut out);
            let mut depth = 0i32;
            let mut j = i;
            while j < b.len() {
                if b[j] == b'{' {
                    depth += 1;
                } else if b[j] == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                j += 1;
            }
            let end = (j + 1).min(b.len());
            out.push(text[i..end].to_owned());
            i = j;
        } else if c == b'\'' {
            flush(&mut start, i, &mut out);
            let e = match text[i + 1..].find('\'') {
                Some(rel) => i + 1 + rel,
                None => b.len() - 1,
            };
            out.push(text[i..=e].to_owned());
            i = e;
        } else if start.is_none() {
            start = Some(i);
        }
        i += 1;
    }
    flush(&mut start, b.len(), &mut out);
    out
}

/// Split `a=1 b={x*2} c = 'y'` into `(key, value text)` pairs. A new pair starts at a
/// top-level identifier followed by `=` (not `==`); the value is the text up to the next
/// key. Keys are lower case, values trimmed. `ok` is false when text before the first
/// assignment is not empty.
///
/// ```
/// use lohuwika_spice::lexer::split_assignments;
/// let (pairs, ok) = split_assignments("a=1 b={x*2} c = 'y'");
/// assert!(ok);
/// assert_eq!(pairs[1], ("b".to_owned(), "{x*2}".to_owned()));
/// assert_eq!(pairs[2], ("c".to_owned(), "'y'".to_owned()));
/// ```
pub fn split_assignments(text: &str) -> (Vec<(String, String)>, bool) {
    struct Key {
        start: usize,
        eq: usize,
        name: String,
    }
    let b = text.as_bytes();
    let mut keys: Vec<Key> = Vec::new();
    let mut depth: i32 = 0;
    let mut quote = false;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        i += 1;
        if c == b'\'' {
            quote = !quote;
            continue;
        }
        if quote {
            continue;
        }
        if c == b'(' || c == b'{' {
            depth += 1;
        } else if (c == b')' || c == b'}') && depth > 0 {
            depth -= 1;
        }
        if depth != 0 {
            continue;
        }
        let start = i - 1;
        let boundary = start == 0 || is_space(b[start - 1]) || b[start - 1] == b',';
        if !boundary || !(c.is_ascii_alphabetic() || c == b'_') {
            continue;
        }
        let mut j = start;
        while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
            j += 1;
        }
        let mut k = j;
        while k < b.len() && is_space(b[k]) {
            k += 1;
        }
        if k < b.len() && b[k] == b'=' && (k + 1 >= b.len() || b[k + 1] != b'=') {
            keys.push(Key {
                start,
                eq: k,
                name: lower(&text[start..j]),
            });
            i = k + 1;
        }
    }
    let ok = match keys.first() {
        None => trim(text).is_empty(),
        Some(k) => trim(&text[..k.start]).is_empty(),
    };
    let mut out = Vec::new();
    for n in 0..keys.len() {
        let vb = keys[n].eq + 1;
        let ve = keys.get(n + 1).map_or(text.len(), |k| k.start);
        let v = trim(&text[vb..ve]).trim_end_matches(',');
        out.push((keys[n].name.clone(), trim(v).to_owned()));
    }
    (out, ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(content: &str) -> Vec<String> {
        let lines = logical_lines(content, "f", false, None);
        lines.into_iter().map(|l| l.orig).collect()
    }

    #[test]
    fn a_comment_starts_at_a_semicolon_or_a_free_standing_dollar() {
        for (line, kept) in [
            ("r1 a b 1k ; x", "r1 a b 1k "),
            ("r1 a b 1k $ x", "r1 a b 1k "),
            ("$ all", ""),
            ("a;b", "a"),
        ] {
            assert_eq!(strip_comment(line), kept, "{line}");
        }
    }

    #[test]
    fn a_comment_sign_in_a_name_quote_or_brace_is_text() {
        for line in ["a$b", "x='a;b'", "x={a ; {b} $ c}", "{'}' ; }"] {
            assert_eq!(strip_comment(line), line, "{line}");
        }
        // A closing brace without an opening one does not hide what follows.
        assert_eq!(strip_comment("a} {b ; c}"), "a} {b ; c}");
    }

    #[test]
    fn only_c_white_space_is_trimmed() {
        assert_eq!(trim(" \t\x0b\x0c\r\na b \n"), "a b");
        // A no-break space is not white space for C `isspace`.
        assert_eq!(trim("\u{a0}a\u{a0}"), "\u{a0}a\u{a0}");
    }

    #[test]
    fn the_first_word_is_lower_case_and_empty_for_a_blank_line() {
        assert_eq!(first_word("  .TRAN 1n 2n"), ".tran");
        assert_eq!(first_word(".end"), ".end");
        assert_eq!(first_word(" \t "), "");
    }

    #[test]
    fn continuation_lines_join_the_line_before_across_comments() {
        let lines = logical_lines(
            "R1 a\r\n* note\r\n\r\n+ B ; c\r\n  R2",
            "f.cir",
            false,
            None,
        );
        assert_eq!(lines.len(), 2);
        assert_eq!(
            (lines[0].orig.as_str(), lines[0].text.as_str()),
            ("R1 a B", "r1 a b")
        );
        assert_eq!((lines[0].loc.line, lines[0].loc.col), (1, 1));
        // Physical line 5, after two blanks.
        assert_eq!((lines[1].loc.line, lines[1].loc.col), (5, 3));
        assert_eq!(lines[1].loc.file, "f.cir");
    }

    #[test]
    fn a_continuation_without_a_line_before_it_stands_alone() {
        let lines = logical_lines("+ a b", "f", false, None);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].orig, "a b");
        // "a" is the third character of "+ a b".
        assert_eq!((lines[0].loc.line, lines[0].loc.col), (1, 3));
    }

    #[test]
    fn lines_with_nothing_but_comments_give_no_logical_line() {
        assert_eq!(texts("a\n+ ; only a comment\n; x\n$ y\n  * z\n+\n"), ["a"]);
        assert_eq!(texts(""), Vec::<String>::new());
    }

    #[test]
    fn the_title_is_the_first_line_even_when_it_looks_like_a_comment() {
        let mut title = String::new();
        let lines = logical_lines("* My deck \nr1", "f", true, Some(&mut title));
        assert_eq!(title, "* My deck");
        assert_eq!((lines.len(), lines[0].loc.line), (1, 2));
        // Without a title the same first line is a comment.
        assert_eq!(texts("My deck\n* c"), ["My deck"]);
    }

    #[test]
    fn a_byte_order_mark_is_dropped_only_at_the_start_of_the_file() {
        assert_eq!(texts("\u{feff}r1"), ["r1"]);
        assert_eq!(texts("r1\n\u{feff}r2"), ["r1", "\u{feff}r2"]);
    }

    #[test]
    fn a_path_argument_may_be_quoted_and_leaves_the_rest() {
        for (line, path, rest) in [
            (".include a.lib", "a.lib", ""),
            (".lib  \"my dir/a.lib\"  TT ", "my dir/a.lib", "TT"),
            (".lib 'a b.lib' ss", "a b.lib", "ss"),
            (".lib a.lib tt x", "a.lib", "tt x"),
        ] {
            assert_eq!(
                path_argument(line),
                (path.to_owned(), rest.to_owned()),
                "{line}"
            );
        }
    }

    #[test]
    fn a_missing_or_unclosed_path_argument_takes_what_is_there() {
        assert_eq!(path_argument(".include"), (String::new(), String::new()));
        // Without the closing quote the path runs to the end of the line.
        assert_eq!(
            path_argument(".include \"a b"),
            ("a b".to_owned(), String::new())
        );
    }
}
