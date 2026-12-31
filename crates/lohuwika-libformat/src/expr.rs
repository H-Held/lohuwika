// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Parser for the expression subset of SPEC section 15. The parser does not
//! evaluate; it checks syntax and records every name that is used, so that
//! the part checker can resolve them. Offsets are byte offsets.

use crate::util::{is_c_space, trim};

/// A name used by an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseKind {
    /// Identifier used as a value.
    Name,
    /// Function call (name, argument count).
    Call,
    /// Node name inside V().
    Node,
    /// Pin or element name inside I().
    Current,
    /// Argument of rising()/falling().
    EdgeArg,
    /// Argument of in_state().
    StateArg,
}

/// One recorded use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExprUse {
    pub kind: UseKind,
    pub name: String,
    /// Byte offset in the expression text.
    pub pos: usize,
    /// Argument count, for calls.
    pub argc: usize,
}

/// Result of parsing an expression.
#[derive(Debug, Clone, Default)]
pub struct ExprResult {
    pub ok: bool,
    pub err_pos: usize,
    pub error: String,
    pub uses: Vec<ExprUse>,
    /// Offsets of numbers with the suffix `M`.
    pub mega_warnings: Vec<usize>,
}

#[derive(Debug)]
struct SyntaxError {
    pos: usize,
    msg: String,
}

type Res<T> = Result<T, SyntaxError>;

fn err<T>(pos: usize, msg: impl Into<String>) -> Res<T> {
    Err(SyntaxError {
        pos,
        msg: msg.into(),
    })
}

/// Built-in function with its argument range (`max == None` = unlimited).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FunctionInfo {
    pub name: &'static str,
    pub min_args: usize,
    pub max_args: Option<usize>,
}

const FUNCTIONS: &[FunctionInfo] = &[
    FunctionInfo {
        name: "abs",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "sqrt",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "exp",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "ln",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "log",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "log10",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "sin",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "cos",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "tan",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "asin",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "acos",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "atan",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "sinh",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "cosh",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "tanh",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "floor",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "ceil",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "round",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "sgn",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "u",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "uramp",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "ddt",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "atan2",
        min_args: 2,
        max_args: Some(2),
    },
    FunctionInfo {
        name: "pow",
        min_args: 2,
        max_args: Some(2),
    },
    FunctionInfo {
        name: "pwr",
        min_args: 2,
        max_args: Some(2),
    },
    FunctionInfo {
        name: "min",
        min_args: 2,
        max_args: None,
    },
    FunctionInfo {
        name: "max",
        min_args: 2,
        max_args: None,
    },
    FunctionInfo {
        name: "limit",
        min_args: 3,
        max_args: Some(3),
    },
    FunctionInfo {
        name: "if",
        min_args: 3,
        max_args: Some(3),
    },
    FunctionInfo {
        name: "V",
        min_args: 1,
        max_args: Some(2),
    },
    FunctionInfo {
        name: "I",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "rising",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "falling",
        min_args: 1,
        max_args: Some(1),
    },
    FunctionInfo {
        name: "in_state",
        min_args: 1,
        max_args: Some(1),
    },
];

/// All built-in functions in table order.
pub fn builtin_functions() -> &'static [FunctionInfo] {
    FUNCTIONS
}

/// Looks up a built-in function; `v` and `i` are accepted as `V` and `I`.
pub fn find_function(name: &str) -> Option<&'static FunctionInfo> {
    let n = match name {
        "v" => "V",
        "i" => "I",
        other => other,
    };
    FUNCTIONS.iter().find(|f| f.name == n)
}

/// Built-in names usable as values.
pub const BUILTIN_NAMES: &[&str] = &["time", "temp", "pi", "time_in_state"];

/// Names that may not be used for parameters, signals, variables or curves.
pub fn is_reserved_name(name: &str) -> bool {
    BUILTIN_NAMES.contains(&name) || name == "v" || name == "i" || find_function(name).is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokKind {
    Number,
    Ident,
    Op,
    LParen,
    RParen,
    Comma,
    End,
}

#[derive(Debug, Clone)]
struct Token {
    kind: TokKind,
    text: String,
    pos: usize,
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

fn is_ident_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

const SUFFIXES: &[&str] = &["f", "p", "n", "u", "m", "k", "meg", "g", "t"];

const TWO_CHAR_OPS: &[&str] = &["**", "==", "!=", "<=", ">=", "&&", "||"];

fn lex_number(s: &str, start: usize, mega: &mut Vec<usize>) -> Res<Token> {
    let b = s.as_bytes();
    let mut i = start;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if j < b.len() && b[j].is_ascii_digit() {
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    let suffix_start = i;
    while i < b.len() && b[i].is_ascii_alphabetic() {
        i += 1;
    }
    let suffix = &s[suffix_start..i];
    if !suffix.is_empty() {
        let low = suffix.to_ascii_lowercase();
        if !SUFFIXES.contains(&low.as_str()) {
            return err(
                suffix_start,
                format!(
                    "`{}`: letters after a number must be one SPICE suffix (f p n u m k meg g t); \
                     units are not allowed in expressions",
                    &s[start..i]
                ),
            );
        }
        if suffix == "M" {
            mega.push(suffix_start);
        }
    }
    if i < b.len() && (b[i] == b'_' || b[i].is_ascii_digit()) {
        return err(i, "malformed number");
    }
    // The suffix counts too: `1e300g` has no finite value.
    let factor = match suffix.to_ascii_lowercase().as_str() {
        "k" => 1e3,
        "meg" => 1e6,
        "g" => 1e9,
        "t" => 1e12,
        _ => 1.0,
    };
    if s[start..suffix_start]
        .parse::<f64>()
        .is_ok_and(|v| !(v * factor).is_finite())
    {
        return err(start, format!("`{}` is too large", &s[start..i]));
    }
    Ok(Token {
        kind: TokKind::Number,
        text: s[start..i].to_string(),
        pos: start,
    })
}

fn lex(s: &str, mega: &mut Vec<usize>) -> Res<Vec<Token>> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    loop {
        while i < b.len() && is_c_space(b[i] as char) {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let c = b[i];
        let pos = i;
        if c.is_ascii_digit() || (c == b'.' && i + 1 < b.len() && b[i + 1].is_ascii_digit()) {
            out.push(lex_number(s, i, mega)?);
            i = out.last().map_or(i, |t| t.pos + t.text.len());
            continue;
        }
        if is_ident_start(c) {
            let mut j = i;
            while j < b.len() && is_ident_char(b[j]) {
                j += 1;
            }
            out.push(Token {
                kind: TokKind::Ident,
                text: s[i..j].to_string(),
                pos,
            });
            i = j;
            continue;
        }
        let single = match c {
            b'(' => Some(TokKind::LParen),
            b')' => Some(TokKind::RParen),
            b',' => Some(TokKind::Comma),
            _ => None,
        };
        if let Some(kind) = single {
            out.push(Token {
                kind,
                text: (c as char).to_string(),
                pos,
            });
            i += 1;
            continue;
        }
        if let Some(op) = TWO_CHAR_OPS
            .iter()
            .find(|op| b[i..].starts_with(op.as_bytes()))
        {
            out.push(Token {
                kind: TokKind::Op,
                text: (*op).to_string(),
                pos,
            });
            i += 2;
            continue;
        }
        if b"+-*/^<>!?:".contains(&c) {
            out.push(Token {
                kind: TokKind::Op,
                text: (c as char).to_string(),
                pos,
            });
            i += 1;
            continue;
        }
        if c == b'=' {
            return err(pos, "single `=` is not an operator; use `==` to compare");
        }
        if c == b'{' || c == b'}' {
            return err(
                pos,
                "braces are only used around a whole value, not inside an expression",
            );
        }
        // `pos` is a character boundary: the lexer only steps over whole tokens.
        let shown = s[pos..]
            .chars()
            .next()
            .map_or_else(String::new, |ch| ch.to_string());
        return err(pos, format!("unexpected character `{shown}`"));
    }
    out.push(Token {
        kind: TokKind::End,
        text: String::new(),
        pos: s.len(),
    });
    Ok(out)
}

/// Recursive-descent parser over the tokens of an expression. Its nesting is kept on an
/// explicit stack (`steps`), so deep input does not consume the thread stack.
struct Parser<'a> {
    toks: Vec<Token>,
    p: usize,
    uses: &'a mut Vec<ExprUse>,
    steps: Vec<Step>,
}

/// Binary levels from the loosest (`||`) to the tightest (`* /`); the operand of the last
/// level is a unary expression.
const LEVELS: [&[&str]; 6] = [
    &["||"],
    &["&&"],
    &["==", "!="],
    &["<", "<=", ">", ">="],
    &["+", "-"],
    &["*", "/"],
];

/// Grammar position of the explicit parser stack. The grammar is the recursive descent
/// of the C++ reference, unrolled onto a stack so that nesting does not consume the
/// thread stack.
#[derive(Clone, Copy)]
enum Nt {
    /// `c ? a : b`, the top level.
    Ternary,
    /// Binary level `k` of [`LEVELS`].
    Level(u8),
    /// Prefix operators and the operand below them.
    Unary,
    /// Primary and the `^` / `**` tail.
    Power,
    /// Number, group, name or call.
    Primary,
}

/// Work after a nonterminal's sub-parse returned.
enum Cont {
    /// After the condition of a ternary: `?` starts the then-branch.
    TernaryCond,
    /// After the then-branch: `:` and the else-branch.
    TernaryColon,
    /// After an operand of binary level `k`: its operators continue the loop.
    LevelLoop(u8),
    /// After the primary of a power: an optional `^` and a unary operand.
    PowerTail,
    /// After the inner ternary of a group: `)`.
    CloseGroup,
    /// After argument number `argc` of the call to `id`.
    CallArg { id: Token, argc: usize },
}

/// One item of the explicit parser stack.
enum Step {
    /// Start a nonterminal.
    Call(Nt),
    /// Continue after a nonterminal.
    Cont(Cont),
}

/// Nonterminal of the operand of binary level `k`.
fn level_operand(k: u8) -> Nt {
    if usize::from(k) + 1 < LEVELS.len() {
        Nt::Level(k + 1)
    } else {
        Nt::Unary
    }
}

impl Parser<'_> {
    fn peek(&self) -> &Token {
        &self.toks[self.p]
    }

    fn next(&mut self) -> Token {
        let t = self.toks[self.p].clone();
        if self.p + 1 < self.toks.len() {
            self.p += 1;
        }
        t
    }

    fn is_op(&self, op: &str) -> bool {
        let t = self.peek();
        t.kind == TokKind::Op && t.text == op
    }

    fn found(&self) -> String {
        let t = self.peek();
        if t.kind == TokKind::End {
            "end of expression".to_string()
        } else {
            format!("`{}`", t.text)
        }
    }

    fn expect(&mut self, kind: TokKind, what: &str) -> Res<()> {
        if self.peek().kind != kind {
            return err(
                self.peek().pos,
                format!("expected {what}, found {}", self.found()),
            );
        }
        self.next();
        Ok(())
    }

    fn parse_all(&mut self) -> Res<()> {
        self.steps.push(Step::Call(Nt::Ternary));
        self.run()?;
        if self.peek().kind != TokKind::End {
            let t = self.peek();
            return err(t.pos, format!("unexpected `{}`", t.text));
        }
        Ok(())
    }

    /// Run the explicit stack until it is empty.
    fn run(&mut self) -> Res<()> {
        while let Some(step) = self.steps.pop() {
            match step {
                Step::Call(nt) => self.call(nt)?,
                Step::Cont(c) => self.resume(c)?,
            }
        }
        Ok(())
    }

    /// Start nonterminal `nt`; its continuations are pushed before its first sub-parse.
    fn call(&mut self, nt: Nt) -> Res<()> {
        match nt {
            Nt::Ternary => {
                self.steps.push(Step::Cont(Cont::TernaryCond));
                self.steps.push(Step::Call(Nt::Level(0)));
            }
            Nt::Level(k) => {
                self.steps.push(Step::Cont(Cont::LevelLoop(k)));
                self.steps.push(Step::Call(level_operand(k)));
            }
            Nt::Unary => {
                if self.is_op("-") || self.is_op("+") || self.is_op("!") {
                    self.next();
                    self.steps.push(Step::Call(Nt::Unary));
                } else {
                    self.steps.push(Step::Call(Nt::Power));
                }
            }
            Nt::Power => {
                self.steps.push(Step::Cont(Cont::PowerTail));
                self.steps.push(Step::Call(Nt::Primary));
            }
            Nt::Primary => self.primary()?,
        }
        Ok(())
    }

    /// Continue after a sub-parse.
    fn resume(&mut self, c: Cont) -> Res<()> {
        match c {
            Cont::TernaryCond => {
                if self.is_op("?") {
                    self.next();
                    self.steps.push(Step::Cont(Cont::TernaryColon));
                    self.steps.push(Step::Call(Nt::Ternary));
                }
            }
            Cont::TernaryColon => {
                if !self.is_op(":") {
                    return err(
                        self.peek().pos,
                        format!("expected `:` of `c ? a : b`, found {}", self.found()),
                    );
                }
                self.next();
                self.steps.push(Step::Call(Nt::Ternary));
            }
            Cont::LevelLoop(k) => {
                let ops = LEVELS.get(usize::from(k)).copied().unwrap_or(&[]);
                if ops.iter().any(|op| self.is_op(op)) {
                    self.next();
                    self.steps.push(Step::Cont(Cont::LevelLoop(k)));
                    self.steps.push(Step::Call(level_operand(k)));
                }
            }
            Cont::PowerTail => {
                // right associative, allows 2^-1
                if self.is_op("^") || self.is_op("**") {
                    self.next();
                    self.steps.push(Step::Call(Nt::Unary));
                }
            }
            Cont::CloseGroup => self.expect(TokKind::RParen, "`)`")?,
            Cont::CallArg { id, argc } => {
                if self.peek().kind == TokKind::Comma {
                    self.next();
                    self.steps
                        .push(Step::Cont(Cont::CallArg { id, argc: argc + 1 }));
                    self.steps.push(Step::Call(Nt::Ternary));
                } else {
                    self.expect(TokKind::RParen, "`,` or `)`")?;
                    self.uses.push(ExprUse {
                        kind: UseKind::Call,
                        name: id.text,
                        pos: id.pos,
                        argc,
                    });
                }
            }
        }
        Ok(())
    }

    fn primary(&mut self) -> Res<()> {
        let tk = self.peek().clone();
        match tk.kind {
            TokKind::Number => {
                self.next();
                Ok(())
            }
            TokKind::LParen => {
                self.next();
                self.steps.push(Step::Cont(Cont::CloseGroup));
                self.steps.push(Step::Call(Nt::Ternary));
                Ok(())
            }
            TokKind::Ident => {
                let id = self.next();
                if self.peek().kind == TokKind::LParen {
                    self.call_named(id)
                } else {
                    self.uses.push(ExprUse {
                        kind: UseKind::Name,
                        name: id.text,
                        pos: id.pos,
                        argc: 0,
                    });
                    Ok(())
                }
            }
            TokKind::End => err(tk.pos, "expression ends too early"),
            _ => err(tk.pos, format!("unexpected `{}`", tk.text)),
        }
    }

    /// Argument of V(), I(), rising(), ...: a single node or name token.
    fn name_arg(&mut self, what: &str) -> Res<Token> {
        let tk = self.peek().clone();
        if tk.kind == TokKind::Ident {
            return Ok(self.next());
        }
        if tk.kind == TokKind::Number && tk.text.bytes().all(|c| c.is_ascii_digit()) {
            return Ok(self.next());
        }
        err(tk.pos, format!("expected {what}"))
    }

    /// Call of `id` whose `(` is the current token. Name-argument functions are parsed
    /// here; other calls push their arguments on the stack.
    fn call_named(&mut self, id: Token) -> Res<()> {
        self.next(); // (
        let n = id.text.clone();
        let is_v = n == "V" || n == "v";
        let is_i = n == "I" || n == "i";
        if is_v || is_i || n == "rising" || n == "falling" || n == "in_state" {
            let (kind, what) = if is_v {
                (UseKind::Node, "a node name")
            } else if is_i {
                (UseKind::Current, "a pin or element name")
            } else if n == "in_state" {
                (UseKind::StateArg, "a state name")
            } else {
                (UseKind::EdgeArg, "an input name")
            };
            let mut argc = 0usize;
            if self.peek().kind != TokKind::RParen {
                loop {
                    let a = self.name_arg(what)?;
                    self.uses.push(ExprUse {
                        kind,
                        name: a.text,
                        pos: a.pos,
                        argc: 0,
                    });
                    argc += 1;
                    if self.peek().kind == TokKind::Comma {
                        self.next();
                        continue;
                    }
                    break;
                }
            }
            self.expect(TokKind::RParen, "`)`")?;
            self.uses.push(ExprUse {
                kind: UseKind::Call,
                name: n,
                pos: id.pos,
                argc,
            });
            return Ok(());
        }
        if self.peek().kind != TokKind::RParen {
            self.steps.push(Step::Cont(Cont::CallArg { id, argc: 1 }));
            self.steps.push(Step::Call(Nt::Ternary));
            return Ok(());
        }
        self.expect(TokKind::RParen, "`,` or `)`")?;
        self.uses.push(ExprUse {
            kind: UseKind::Call,
            name: n,
            pos: id.pos,
            argc: 0,
        });
        Ok(())
    }
}

fn parse_inner(text: &str, res: &mut ExprResult) -> Res<()> {
    if trim(text).is_empty() {
        return err(0, "empty expression");
    }
    let toks = lex(text, &mut res.mega_warnings)?;
    let mut parser = Parser {
        toks,
        p: 0,
        uses: &mut res.uses,
        steps: Vec::new(),
    };
    parser.parse_all()
}

/// Parses an expression and records its names.
pub fn parse_expression(text: &str) -> ExprResult {
    let mut res = ExprResult::default();
    match parse_inner(text, &mut res) {
        Ok(()) => res.ok = true,
        Err(e) => {
            res.ok = false;
            res.err_pos = e.pos;
            res.error = e.msg;
        }
    }
    res
}

/// Parses "target = expression". Returns the result plus the target name and
/// its byte offset.
pub fn parse_assignment(text: &str) -> (ExprResult, String, usize) {
    let b = text.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    while i < n && is_c_space(b[i] as char) {
        i += 1;
    }
    let mut j = i;
    while j < n && is_ident_char(b[j]) {
        j += 1;
    }
    let mut k = j;
    while k < n && is_c_space(b[k] as char) {
        k += 1;
    }
    let bad = j == i
        || !is_ident_start(b[i])
        || k >= n
        || b[k] != b'='
        || (k + 1 < n && b[k + 1] == b'=');
    if bad {
        let r = ExprResult {
            ok: false,
            err_pos: i,
            error: "an action must have the form `variable = expression`".to_string(),
            ..ExprResult::default()
        };
        return (r, String::new(), 0);
    }
    let target = text[i..j].to_string();
    let mut r = parse_expression(&text[k + 1..]);
    let shift = k + 1;
    if !r.ok {
        r.err_pos += shift;
    }
    for u in &mut r.uses {
        u.pos += shift;
    }
    for m in &mut r.mega_warnings {
        *m += shift;
    }
    (r, target, i)
}

#[cfg(test)]
mod tests;
