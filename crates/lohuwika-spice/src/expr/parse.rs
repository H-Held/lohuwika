// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Lexer and recursive-descent parser of SPICE expressions.
//!
//! Grammar (lowest precedence first): `?:` (right associative), `||`, `&&`,
//! `== != < <= > >=`, `+ -`, `* /`, unary `- + !`, `**`/`^` (left associative as in
//! ngspice-46: `2**3**2 = 64`, `-x**2 = -(x**2)`), primary.

use super::number::{mantissa_length, scaled_value};
use super::tree::{node, number, ExprError, ExprKind, ExprPtr};
use crate::lexer::{lower, trim};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tok {
    Num,
    Ident,
    Op,
    LParen,
    RParen,
    Comma,
    Question,
    Colon,
    End,
}

#[derive(Clone, Debug)]
struct Token {
    kind: Tok,
    text: String,
    value: f64,
    pos: usize,
}

/// Parser over a token list produced by the lexer. The grammar is evaluated with an
/// explicit stack (`steps`, `vals`), so nesting does not consume the thread stack.
struct Parser<'s> {
    src: &'s str,
    toks: Vec<Token>,
    at: usize,
    /// Nesting of parentheses, arguments and unary signs (see [`Parser::enter`]).
    depth: usize,
    /// Pending work: nonterminal calls and their continuations.
    steps: Vec<Step>,
    /// Values produced by the completed nonterminals.
    vals: Vec<ExprPtr>,
}

/// Maximum nesting of parentheses, arguments and unary signs, and maximum depth of the
/// tree. Deeper input is an error. The C++ reference accepts about 1000 nested
/// parentheses and 2000-term chains and overflows its stack at about 3000 and 5000; this
/// limit is far above that, and every stage of the pipeline is iterative, so the limit
/// only bounds the memory used for hostile input.
pub(crate) const MAX_DEPTH: usize = 100_000;

/// Nonterminals of the grammar, started by [`Step::Call`].
#[derive(Clone, Copy)]
enum Nt {
    /// `?:` (right associative), the top level.
    Ternary,
    /// Binary operators with binding strength at least the argument.
    Binary(u8),
    /// Prefix `- + !` and the operand below them.
    Unary,
    /// Primary with `**` / `^` loop.
    Power,
    /// Exponent operand: optional sign and a primary.
    PowerOperand,
    /// Number, parenthesised expression, name, call or `v()`/`i()`.
    Primary,
}

/// Work after a nonterminal's sub-call returned (the recursion's return path).
enum Cont {
    /// Leave one nesting level.
    Leave,
    /// Prefix operator `op` whose operand is on the value stack.
    Prefix(&'static str),
    /// Loop of binary operators at binding strength `min`.
    BinLoop { min: u8 },
    /// Right operand of `op` (strength `min`) is on the value stack.
    BinRhs { op: &'static str, min: u8 },
    /// Condition of `?:` is on the value stack.
    TernaryCond,
    /// Then-branch of `?:` is on the value stack.
    TernaryThen,
    /// Else-branch of `?:` is on the value stack.
    TernaryElse,
    /// Closing parenthesis of a group.
    CloseParen,
    /// `n` call arguments are on the value stack; `name` is the function.
    CallArg { name: String, n: usize },
    /// Power loop after a primary.
    PowLoop,
    /// `**` operand is on the value stack.
    PowCombine,
}

/// One item of the explicit parser stack.
enum Step {
    /// Start a nonterminal.
    Call(Nt),
    /// Continue after a nonterminal.
    Cont(Cont),
}

/// Binding strength of the left-associative binary operators of the levels `||`, `&&`,
/// comparisons, `+ -` and `* /` (`**` is handled by the power loop).
fn binary_prec(text: &str) -> Option<u8> {
    match text {
        "||" => Some(1),
        "&&" => Some(2),
        "==" | "!=" | "<" | "<=" | ">" | ">=" => Some(3),
        "+" | "-" => Some(4),
        "*" | "/" => Some(5),
        _ => None,
    }
}

impl<'s> Parser<'s> {
    /// Enter one level of nesting; the matching [`Cont::Leave`] leaves it again.
    fn enter(&mut self) -> Result<(), ExprError> {
        if self.depth >= MAX_DEPTH {
            return self.fail(&format!(
                "expression nested too deeply (depth > {MAX_DEPTH})"
            ));
        }
        self.depth += 1;
        Ok(())
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    /// Error with the position of the current token (as the C++ reference).
    fn fail<T>(&self, msg: &str) -> Result<T, ExprError> {
        let pos = self.toks.get(self.at).map_or(self.src.len(), |t| t.pos);
        Err(ExprError::new(format!(
            "{msg} at position {pos} in '{}'",
            self.src
        )))
    }

    fn peek(&self) -> &Token {
        // The token list always ends with Tok::End, and `at` never passes it.
        &self.toks[self.at.min(self.toks.len() - 1)]
    }

    fn advance(&mut self) {
        if self.at + 1 < self.toks.len() {
            self.at += 1;
        }
    }

    /// Split the source into tokens; `v(...)` and `i(...)` arguments become raw names.
    fn lex(src: &'s str) -> Result<Vec<Token>, ExprError> {
        let mut p = Parser {
            src,
            toks: Vec::new(),
            at: 0,
            depth: 0,
            steps: Vec::new(),
            vals: Vec::new(),
        };
        let s = src.as_bytes();
        let mut i = 0;
        let mut quote_open = false;
        while i < s.len() {
            let c = s[i];
            if c.is_ascii_whitespace() {
                i += 1;
                continue;
            }
            let mut t = Token {
                kind: Tok::Op,
                text: String::from_utf8_lossy(&s[i..i + 1]).into_owned(),
                value: 0.0,
                pos: i,
            };
            if c.is_ascii_digit() || (c == b'.' && i + 1 < s.len() && s[i + 1].is_ascii_digit()) {
                let m = mantissa_length(&s[i..]);
                let mut j = i + m;
                while j < s.len() && s[j].is_ascii_alphabetic() {
                    j += 1;
                }
                t.kind = Tok::Num;
                t.text = src[i..j].to_owned();
                let Some(value) = scaled_value(&src[i..i + m], &src[i + m..j]) else {
                    p.at = p.toks.len();
                    p.toks.push(t.clone());
                    return p.fail(&format!("number out of range '{}'", t.text));
                };
                t.value = value;
                p.toks.push(t);
                i = j;
                continue;
            }
            if c.is_ascii_alphabetic() || c == b'_' {
                let mut j = i;
                while j < s.len() && (s[j].is_ascii_alphanumeric() || s[j] == b'_') {
                    j += 1;
                }
                t.kind = Tok::Ident;
                t.text = lower(&src[i..j]);
                let mut k = j;
                while k < s.len() && s[k].is_ascii_whitespace() {
                    k += 1;
                }
                if (t.text == "v" || t.text == "i") && k < s.len() && s[k] == b'(' {
                    // Raw names up to the closing parenthesis.
                    let Some(rel) = src[k..].find(')') else {
                        p.at = p.toks.len();
                        p.toks.push(t.clone());
                        return p.fail(&format!("missing ')' after {}(", t.text));
                    };
                    let close = k + rel;
                    t.text = format!("{}({})", t.text, lower(&src[k + 1..close]));
                    p.toks.push(t);
                    i = close + 1;
                    continue;
                }
                p.toks.push(t);
                i = j;
                continue;
            }
            let two = s.get(i..i + 2);
            if matches!(
                two,
                Some(b"**" | b"==" | b"!=" | b"<=" | b">=" | b"&&" | b"||")
            ) {
                t.text = src[i..i + 2].to_owned();
                p.toks.push(t);
                i += 2;
                continue;
            }
            match c {
                b'(' | b'{' => t.kind = Tok::LParen,
                b')' | b'}' => t.kind = Tok::RParen,
                b'\'' => {
                    t.kind = if quote_open { Tok::RParen } else { Tok::LParen };
                    quote_open = !quote_open;
                }
                b',' => t.kind = Tok::Comma,
                b'?' => t.kind = Tok::Question,
                b':' => t.kind = Tok::Colon,
                b'+' | b'-' | b'*' | b'/' | b'^' | b'<' | b'>' | b'!' => t.kind = Tok::Op,
                _ => {
                    p.at = p.toks.len();
                    p.toks.push(t);
                    return p.fail(&format!(
                        "unknown character '{}'",
                        String::from_utf8_lossy(&s[i..i + 1])
                    ));
                }
            }
            p.toks.push(t);
            i += 1;
        }
        p.toks.push(Token {
            kind: Tok::End,
            text: "<end>".to_owned(),
            value: 0.0,
            pos: s.len(),
        });
        Ok(p.toks)
    }

    /// Consume the operator `op` if it is the current token.
    fn accept_op(&mut self, op: &str) -> bool {
        let t = self.peek();
        if t.kind == Tok::Op && t.text == op {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, k: Tok, what: &str) -> Result<(), ExprError> {
        if self.peek().kind != k {
            let found = self.peek().text.clone();
            return self.fail(&format!("expected {what}, found '{found}'"));
        }
        self.advance();
        Ok(())
    }

    fn binary(op: &'static str, a: ExprPtr, b: ExprPtr) -> ExprPtr {
        node(ExprKind::Binary(op), vec![a, b])
    }

    /// Parse a whole ternary expression (the grammar's top level).
    fn ternary(&mut self) -> Result<ExprPtr, ExprError> {
        self.steps.push(Step::Call(Nt::Ternary));
        self.run()
    }

    /// Run the explicit stack until it is empty and return the single value left. The
    /// grammar is the recursive descent of the C++ reference, unrolled onto `steps` so
    /// that nesting is limited by [`MAX_DEPTH`] and not by the thread stack.
    fn run(&mut self) -> Result<ExprPtr, ExprError> {
        while let Some(step) = self.steps.pop() {
            match step {
                Step::Call(nt) => self.call(nt)?,
                Step::Cont(c) => self.resume(c)?,
            }
        }
        self.pop_value()
    }

    fn pop_value(&mut self) -> Result<ExprPtr, ExprError> {
        self.vals
            .pop()
            .ok_or_else(|| ExprError::new("internal: expression parser stack"))
    }

    /// Consume the first of the prefix operators `ops` that is the current token.
    fn accept_prefix(&mut self, ops: &[&'static str]) -> Option<&'static str> {
        for op in ops {
            if self.accept_op(op) {
                return Some(op_static(op));
            }
        }
        None
    }

    /// Start nonterminal `nt`: push its continuations and then its first sub-call. The
    /// order of the pushes is the order of the recursive calls they replace.
    fn call(&mut self, nt: Nt) -> Result<(), ExprError> {
        match nt {
            Nt::Ternary => {
                self.enter()?;
                self.steps.push(Step::Cont(Cont::Leave));
                self.steps.push(Step::Cont(Cont::TernaryCond));
                self.steps.push(Step::Call(Nt::Binary(1)));
            }
            Nt::Binary(min) => {
                self.steps.push(Step::Cont(Cont::BinLoop { min }));
                self.steps.push(Step::Call(Nt::Unary));
            }
            Nt::Unary => match self.accept_prefix(&["-", "+", "!"]) {
                Some(op) => {
                    self.enter()?;
                    self.steps.push(Step::Cont(Cont::Leave));
                    self.steps.push(Step::Cont(Cont::Prefix(op)));
                    self.steps.push(Step::Call(Nt::Unary));
                }
                None => self.steps.push(Step::Call(Nt::Power)),
            },
            Nt::Power => {
                self.steps.push(Step::Cont(Cont::PowLoop));
                self.steps.push(Step::Call(Nt::Primary));
            }
            Nt::PowerOperand => match self.accept_prefix(&["-", "+"]) {
                Some(op) => {
                    self.enter()?;
                    self.steps.push(Step::Cont(Cont::Leave));
                    self.steps.push(Step::Cont(Cont::Prefix(op)));
                    self.steps.push(Step::Call(Nt::PowerOperand));
                }
                None => self.steps.push(Step::Call(Nt::Primary)),
            },
            Nt::Primary => self.primary()?,
        }
        Ok(())
    }

    /// Continue a started nonterminal; its operands are on the value stack.
    fn resume(&mut self, c: Cont) -> Result<(), ExprError> {
        match c {
            Cont::Leave => self.leave(),
            Cont::Prefix(op) => {
                let operand = self.pop_value()?;
                self.vals.push(node(ExprKind::Unary(op), vec![operand]));
            }
            Cont::BinLoop { min } => {
                let next = self.peek();
                let found = if next.kind == Tok::Op {
                    binary_prec(&next.text)
                        .filter(|&p| p >= min)
                        .map(|p| (op_static(&next.text), p))
                } else {
                    None
                };
                if let Some((op, prec)) = found {
                    self.advance();
                    self.steps.push(Step::Cont(Cont::BinRhs { op, min }));
                    self.steps.push(Step::Call(Nt::Binary(prec + 1)));
                }
            }
            Cont::BinRhs { op, min } => {
                let r = self.pop_value()?;
                let l = self.pop_value()?;
                self.vals.push(Self::binary(op, l, r));
                self.steps.push(Step::Cont(Cont::BinLoop { min }));
            }
            Cont::TernaryCond => {
                if self.peek().kind == Tok::Question {
                    self.advance();
                    self.steps.push(Step::Cont(Cont::TernaryThen));
                    self.steps.push(Step::Call(Nt::Ternary));
                }
            }
            Cont::TernaryThen => {
                self.expect(Tok::Colon, "':'")?;
                self.steps.push(Step::Cont(Cont::TernaryElse));
                self.steps.push(Step::Call(Nt::Ternary));
            }
            Cont::TernaryElse => {
                let b = self.pop_value()?;
                let a = self.pop_value()?;
                let c = self.pop_value()?;
                self.vals.push(node(ExprKind::Ternary, vec![c, a, b]));
            }
            Cont::CloseParen => self.expect(Tok::RParen, "')'")?,
            Cont::CallArg { name, n } => {
                if self.peek().kind == Tok::Comma {
                    self.advance();
                    self.steps
                        .push(Step::Cont(Cont::CallArg { name, n: n + 1 }));
                    self.steps.push(Step::Call(Nt::Ternary));
                } else {
                    self.expect(Tok::RParen, "')'")?;
                    let at = self
                        .vals
                        .len()
                        .checked_sub(n)
                        .ok_or_else(|| ExprError::new("internal: expression parser stack"))?;
                    let args = self.vals.split_off(at);
                    self.vals.push(node(ExprKind::Call(name), args));
                }
            }
            Cont::PowLoop => {
                if self.accept_op("**") || self.accept_op("^") {
                    self.steps.push(Step::Cont(Cont::PowCombine));
                    self.steps.push(Step::Call(Nt::PowerOperand));
                }
            }
            Cont::PowCombine => {
                let r = self.pop_value()?;
                let l = self.pop_value()?;
                self.vals.push(Self::binary("**", l, r));
                self.steps.push(Step::Cont(Cont::PowLoop));
            }
        }
        Ok(())
    }

    /// Operand: number, parenthesised expression, name, function call or `v()`/`i()`.
    fn primary(&mut self) -> Result<(), ExprError> {
        let t = self.peek().clone();
        match t.kind {
            Tok::Num => {
                self.advance();
                self.vals.push(number(t.value));
            }
            Tok::LParen => {
                self.advance();
                self.steps.push(Step::Cont(Cont::CloseParen));
                self.steps.push(Step::Call(Nt::Ternary));
            }
            Tok::Ident => {
                self.advance();
                if matches!(t.text.as_bytes(), [b'v' | b'i', b'(', ..]) {
                    let e = self.probe(&t.text)?;
                    self.vals.push(e);
                } else if self.peek().kind == Tok::LParen {
                    self.advance();
                    if self.peek().kind == Tok::RParen {
                        self.expect(Tok::RParen, "')'")?;
                        self.vals.push(node(ExprKind::Call(t.text), Vec::new()));
                    } else {
                        self.steps
                            .push(Step::Cont(Cont::CallArg { name: t.text, n: 1 }));
                        self.steps.push(Step::Call(Nt::Ternary));
                    }
                } else {
                    self.vals.push(node(ExprKind::Name(t.text), Vec::new()));
                }
            }
            _ => return self.fail(&format!("operand expected, found '{}'", t.text)),
        }
        Ok(())
    }

    /// Node `v(a)`, `v(a,b)` or device `i(name)` from its raw lexer text.
    fn probe(&mut self, text: &str) -> Result<ExprPtr, ExprError> {
        let inner = &text[2..text.len() - 1];
        let comma = inner.find(',');
        if text.starts_with('i') {
            if comma.is_some() {
                return self.fail("i() with two names is not supported");
            }
            let name = trim(inner).to_owned();
            if name.is_empty() {
                return self.fail(&format!("empty name in {text}"));
            }
            return Ok(node(ExprKind::Current(name), Vec::new()));
        }
        let name = trim(comma.map_or(inner, |c| &inner[..c])).to_owned();
        let name2 = comma.map(|c| trim(&inner[c + 1..]).to_owned());
        if let Some(n2) = &name2 {
            if n2.contains(',') {
                return self.fail("v() with more than two nodes");
            }
        }
        if name.is_empty() || name2.as_ref().is_some_and(|n2| n2.is_empty()) {
            return self.fail(&format!("empty name in {text}"));
        }
        Ok(node(ExprKind::Voltage { name, name2 }, Vec::new()))
    }
}

/// Static text of an operator (the operator tables hold only these).
fn op_static(op: &str) -> &'static str {
    match op {
        "-" => "-",
        "+" => "+",
        "!" => "!",
        "*" => "*",
        "/" => "/",
        "**" => "**",
        "==" => "==",
        "!=" => "!=",
        "<=" => "<=",
        ">=" => ">=",
        "<" => "<",
        ">" => ">",
        "&&" => "&&",
        "||" => "||",
        _ => "?",
    }
}

/// Parse an expression. Outer `{}` or `''` are plain parentheses and allowed.
///
/// ```
/// use lohuwika_spice::expr::{parse_expression, to_string};
/// let e = parse_expression("2**3**2").unwrap();
/// assert_eq!(to_string(&e), "((2 ** 3) ** 2)");
/// ```
///
/// # Errors
/// Empty text, syntax errors (with position), unknown characters.
pub fn parse_expression(text: &str) -> Result<ExprPtr, ExprError> {
    let t = trim(text);
    if t.is_empty() {
        return Err(ExprError::new("empty expression"));
    }
    let toks = Parser::lex(t)?;
    let mut p = Parser {
        src: t,
        toks,
        at: 0,
        depth: 0,
        steps: Vec::new(),
        vals: Vec::new(),
    };
    let e = p.ternary()?;
    if p.peek().kind != Tok::End {
        let found = p.peek().text.clone();
        return p.fail(&format!("unexpected character '{found}'"));
    }
    // Left-associative chains (`1+1+...`) nest the tree without nesting the parser.
    if tree_deeper_than(&e, MAX_DEPTH) {
        return Err(ExprError::new(format!(
            "expression nested too deeply (depth > {MAX_DEPTH})"
        )));
    }
    Ok(e)
}

/// True when the tree below `root` is deeper than `max` levels (iterative walk).
fn tree_deeper_than(root: &ExprPtr, max: usize) -> bool {
    let mut stack: Vec<(&ExprPtr, usize)> = vec![(root, 1)];
    while let Some((n, depth)) = stack.pop() {
        if depth > max {
            return true;
        }
        stack.extend(n.args.iter().map(|a| (a, depth + 1)));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::to_string;

    fn text(src: &str) -> String {
        to_string(&parse_expression(src).expect("parses"))
    }

    fn message(src: &str) -> String {
        match parse_expression(src) {
            Ok(e) => panic!("'{src}' parsed as {}", to_string(&e)),
            Err(e) => e.message().to_owned(),
        }
    }

    #[test]
    fn operators_bind_as_in_the_grammar() {
        // Lowest first: || && comparison +- */ unary **; equal levels group to the left.
        for (src, want) in [
            ("a||b&&c", "(a || (b && c))"),
            ("a&&b<c", "(a && (b < c))"),
            ("a<b+c", "(a < (b + c))"),
            ("a-b-c", "((a - b) - c)"),
            ("a/b*c", "((a / b) * c)"),
            ("-a*b", "((-a) * b)"),
            ("!a**b", "(!(a ** b))"),
            ("a^-b^c", "((a ** (-b)) ** c)"),
        ] {
            assert_eq!(text(src), want, "{src}");
        }
    }

    #[test]
    fn a_single_equals_ampersand_or_bar_is_an_unknown_character() {
        for c in ['=', '&', '|'] {
            let src = format!("1 {c} 2");
            assert_eq!(
                message(&src),
                format!("unknown character '{c}' at position 2 in '{src}'")
            );
        }
    }

    #[test]
    fn an_exponent_takes_a_sign_but_no_not() {
        assert_eq!(text("2**+3"), "(2 ** (+3))");
        assert_eq!(
            message("2**!1"),
            "operand expected, found '!' at position 3 in '2**!1'"
        );
    }

    #[test]
    fn probe_names_are_trimmed_and_lower_case() {
        assert_eq!(text("V( Out , GND )"), "v(out,gnd)");
        assert_eq!(text("I( V1 )"), "i(v1)");
    }

    #[test]
    fn an_empty_probe_name_is_an_error() {
        for (src, pos) in [("v(,b)", 5), ("v(a, )", 6), ("i( )", 4)] {
            // The position is that of the token after the probe: the end of the text.
            let probe = src.to_ascii_lowercase();
            assert_eq!(
                message(src),
                format!("empty name in {probe} at position {pos} in '{src}'")
            );
        }
    }

    #[test]
    fn nesting_is_accepted_up_to_the_limit_exactly() {
        // The whole expression is one level, each parenthesis or sign one more.
        let parens = |n: usize| format!("{}1{}", "(".repeat(n), ")".repeat(n));
        let signs = |n: usize| format!("{}1", "-".repeat(n));
        assert!(parse_expression(&parens(MAX_DEPTH - 1)).is_ok());
        assert!(parse_expression(&signs(MAX_DEPTH - 1)).is_ok());
        for src in [parens(MAX_DEPTH), signs(MAX_DEPTH)] {
            assert!(message(&src)
                .starts_with("expression nested too deeply (depth > 100000) at position "));
        }
    }

    #[test]
    fn tree_depth_counts_the_root_as_one_level() {
        // 1+1+1 is (1 + 1) + 1: three levels.
        let e = parse_expression("1+1+1").expect("parses");
        assert!(!tree_deeper_than(&e, 3));
        assert!(tree_deeper_than(&e, 2));
    }
}
