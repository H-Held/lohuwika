// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Flattening: `.param` scopes (ngspice numparam rules), models, subcircuit expansion with
//! ngspice names, expressions and the report of unsupported items. Port of the flattening
//! part of `engine/src/io/spice_netlist.cpp`.
//!
//! Parameter scopes: global `.param` -> subcircuit defaults -> instance values (evaluated in
//! the caller's scope) -> `.param` inside the subcircuit, in order. Lookup walks the
//! instance stack outwards (dynamic scope). Each level is an entry of an arena
//! (`Flattener::params`, index 0 is global).

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::definitions::{
    collect_definitions, first_assignment, skip_words, words, Definitions, Scope,
};
use super::model::{
    CardParam, Deck, Directive, FlatElement, FlatModel, FlatNetlist, FlattenOptions, PartCard,
    ReportItem, ReportKind,
};
use crate::board::{Coils, NetPin, Used};
use crate::expr::{
    evaluate_parameter_expression, fmt_g17, fold, parse_expression, parse_spice_number, resolve,
    to_string, ExprError, Resolver,
};
use crate::import::{Diagnostic, ABSOLUTE_ZERO};
use crate::lexer::{first_word, split_assignments, tokenize_line, trim, Line, SourceLoc};

/// Values of one parameter level.
struct ParamFrame {
    parent: Option<usize>,
    values: BTreeMap<String, f64>,
}

/// Value of `name` in level `level` or in an outer level.
fn lookup(params: &[ParamFrame], level: usize, name: &str) -> Option<f64> {
    let mut cur = Some(level);
    while let Some(i) = cur {
        let f = &params[i];
        if let Some(v) = f.values.get(name) {
            return Some(*v);
        }
        cur = f.parent;
    }
    None
}

/// One instance level while expanding.
struct Frame {
    /// Scope of the definitions.
    scope: usize,
    /// Instance path, empty at top level.
    path: String,
    /// Port name -> connected net (already flattened) and number of the pin.
    ports: BTreeMap<String, (String, usize)>,
    /// Parameter level (index into the parameter arena).
    params: usize,
    /// Calling instance level.
    caller: Option<Rc<Frame>>,
    /// Nesting depth (top level is 0).
    depth: usize,
}

/// Flattened node name of local node `n` in frame `f`.
fn node_name(f: &Frame, n: &str) -> String {
    if n == "0" {
        return n.to_owned();
    }
    if let Some((net, _)) = f.ports.get(n) {
        return net.clone();
    }
    if f.path.is_empty() {
        n.to_owned()
    } else {
        format!("{}.{n}", f.path)
    }
}

/// Pin of the instance of frame `f` that its local node `n` is.
fn pin_of(f: &Frame, n: &str) -> Option<usize> {
    f.ports.get(n).filter(|_| n != "0").map(|&(_, pin)| pin)
}

/// Flattened device name (ngspice form `r.xk6.r01`) of local device `n` in frame `f`.
fn device_name(f: &Frame, n: &str) -> String {
    match n.chars().next() {
        Some(first) if !f.path.is_empty() => format!("{first}.{}.{n}", f.path),
        _ => n.to_owned(),
    }
}

/// Model types the import supports.
fn model_type_supported(t: &str) -> bool {
    matches!(t, "d" | "npn" | "pnp" | "nmos" | "pmos" | "vdmos" | "sw")
}

/// Directives that the import evaluates or passes on.
fn directive_known(d: &str) -> bool {
    matches!(
        d,
        ".tran"
            | ".tol"
            | ".options"
            | ".option"
            | ".opt"
            | ".ic"
            | ".save"
            | ".print"
            | ".plot"
            | ".temp"
            | ".nodeset"
            | ".op"
            | ".dc"
            | ".ac"
            | ".loop"
            | ".noise"
            | ".pz"
            | ".hb"
            | ".meas"
            | ".measure"
            | ".check"
            | ".fft"
            | ".probe"
            | ".width"
            | ".title"
            | ".step"
            | ".stim"
            | ".board"
    )
}

/// `key = expr` after `offset` in `text`: key and expression text.
fn keyed_expression(text: &str, offset: usize) -> Option<(String, String)> {
    let b = text.as_bytes();
    let mut i = offset;
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    let mut j = i;
    while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
        j += 1;
    }
    let key = text[i..j].to_owned();
    while j < b.len() && b[j].is_ascii_whitespace() {
        j += 1;
    }
    if key.is_empty() || j >= b.len() || b[j] != b'=' {
        return None;
    }
    let expr = trim(&text[j + 1..]);
    if expr.is_empty() {
        return None;
    }
    Some((key, expr.to_owned()))
}

/// Index of the expression of signals in `.meas tran|dc <name> <function> {...}` (LoHuWiKa#220).
/// Every other `{...}` of a directive is a number.
fn measured_expression(tokens: &[String]) -> Option<usize> {
    let word = |k: usize| tokens.get(k).map_or("", String::as_str);
    let measures = matches!(word(0), ".meas" | ".measure") && matches!(word(1), "tran" | "dc");
    let takes = matches!(
        word(3),
        "max" | "min" | "avg" | "rms" | "pp" | "integ" | "find"
    );
    (measures && takes && word(4).starts_with('{')).then_some(4)
}

/// Flattening state.
struct Flattener {
    opt: FlattenOptions,
    out: FlatNetlist,
    defs: Rc<Definitions>,
    params: Vec<ParamFrame>,
    names: BTreeSet<String>,
    reported_models: BTreeSet<String>,
    /// `X` cards without a subcircuit are library parts (LoHuWiKa#010).
    parts: bool,
    /// Coils of the board (LoHuWiKa#178) and whether there is a `.board` line.
    coils: Coils,
    /// The inductors with a coil that has values (LoHuWiKa#362).
    used: Vec<Used>,
    boards: bool,
    /// What the lines outside of subcircuits connect to which net (LoHuWiKa#360).
    connections: Vec<(String, NetPin)>,
}

/// Split the `+feature` and `-feature` words off an `X` card: the rest of the text and the
/// switches in order. Words inside braces and quotes are left alone.
fn split_switches(text: &str) -> (String, Vec<(String, bool)>) {
    let mut rest = String::new();
    let mut switches = Vec::new();
    let mut open = 0_i32;
    let mut quote = false;
    for word in text.split_inclusive(|c: char| c.is_ascii_whitespace()) {
        let w = word.trim();
        let name = w.strip_prefix(['+', '-']).unwrap_or("");
        let plain = name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
        if plain && open == 0 && !quote {
            switches.push((name.to_owned(), w.starts_with('+')));
            continue;
        }
        for c in w.bytes() {
            match c {
                b'{' | b'(' => open += 1,
                b'}' | b')' => open -= 1,
                b'\'' => quote = !quote,
                _ => {}
            }
        }
        rest.push_str(word);
    }
    (rest, switches)
}

impl Flattener {
    /// Report something that is not supported.
    fn note(&mut self, loc: &SourceLoc, element: &str, feature: String, reason: String) {
        self.out.report.push(ReportItem {
            file: loc.file.clone(),
            line: loc.line,
            element: element.to_owned(),
            feature,
            kind: ReportKind::Unsupported,
            reason,
        });
    }

    /// Value of the parameter `n` in level `level`, or of `temper`, the circuit temperature
    /// (LoHuWiKa#218).
    fn name(&self, level: usize, n: &str) -> Option<f64> {
        let temper = || self.out.temperature.filter(|_| n == "temper");
        lookup(&self.params, level, n).or_else(temper)
    }

    /// Value of expression `text` in parameter level `level`.
    fn eval(&self, text: &str, level: usize) -> Result<f64, ExprError> {
        evaluate_parameter_expression(text, |n| self.name(level, n))
    }

    /// Evaluate `.param` assignments into level `into`, repeated until no more progress so
    /// that a parameter may be used before its definition. Failures are reported.
    fn eval_params(
        &mut self,
        ps: &[(String, String)],
        locs: &[SourceLoc],
        into: usize,
        element: &str,
    ) {
        let mut done = vec![false; ps.len()];
        let mut err = vec![String::new(); ps.len()];
        let mut progress = true;
        while progress {
            progress = false;
            for k in 0..ps.len() {
                if done[k] {
                    continue;
                }
                match self.eval(&ps[k].1, into) {
                    Ok(v) => {
                        self.params[into].values.insert(ps[k].0.clone(), v);
                        done[k] = true;
                        progress = true;
                    }
                    Err(e) => err[k] = e.message().to_owned(),
                }
            }
        }
        for k in 0..ps.len() {
            if !done[k] {
                self.note(
                    &locs[k],
                    element,
                    format!(".param {}", ps[k].0),
                    err[k].clone(),
                );
            }
        }
    }

    /// Evaluate the global `.param` lines; `overrides` replace theirs.
    fn global_params(&mut self, scope: &Scope, overrides: &[(String, f64)]) {
        let stepped = |name: &str| overrides.iter().any(|(n, _)| n == name);
        let (params, locs): (Vec<_>, Vec<_>) = scope
            .params
            .iter()
            .zip(&scope.param_locs)
            .filter(|(p, _)| !stepped(&p.0))
            .map(|(p, l)| (p.clone(), l.clone()))
            .unzip();
        for (name, value) in overrides {
            self.params[0].values.insert(name.clone(), *value);
        }
        self.eval_params(&params, &locs, 0, "");
    }

    /// Temperature of the `.temp` line `l`; `None`: the importer refuses the line.
    fn temperature_of(&self, l: &Line) -> Option<f64> {
        let tokens = tokenize_line(&l.text);
        let [_, value] = tokens.as_slice() else {
            return None;
        };
        let celsius = self.eval(value, 0).ok()?;
        (celsius.is_finite() && celsius > ABSOLUTE_ZERO).then_some(celsius)
    }

    /// Value token: `{...}` and `'...'` are evaluated (formatted with 17 digits), other
    /// tokens are kept. A failed expression is reported and kept as written.
    fn value_token(&mut self, f: &Frame, tok: &str, loc: &SourceLoc, element: &str) -> String {
        if !(tok.starts_with('{') || tok.starts_with('\'')) {
            return tok.to_owned();
        }
        match self.eval(tok, f.params) {
            Ok(v) => fmt_g17(v),
            Err(e) => {
                self.note(
                    loc,
                    element,
                    format!("parameter expression {tok}"),
                    e.message().to_owned(),
                );
                tok.to_owned()
            }
        }
    }

    /// Expression `{...}` of signals (LoHuWiKa#220): parameters become numbers, signals stay.
    fn signal_expression(
        &mut self,
        f: &Frame,
        tok: &str,
        loc: &SourceLoc,
        element: &str,
    ) -> String {
        let r = Resolver {
            param: Some(Box::new(|n: &str| self.name(f.params, n))),
            ..Default::default()
        };
        let resolved = parse_expression(tok).and_then(|e| resolve(&e, &r));
        drop(r);
        match resolved {
            Ok(e) => format!("{{{}}}", to_string(&e)),
            Err(e) => {
                self.note(
                    loc,
                    element,
                    format!("expression {tok}"),
                    e.message().to_owned(),
                );
                tok.to_owned()
            }
        }
    }

    /// Subcircuit definition visible from scope `scope` (lexical lookup).
    fn find_subckt(&self, scope: usize, name: &str) -> Option<usize> {
        let mut s = Some(scope);
        while let Some(i) = s {
            if let Some(&id) = self.defs.scopes[i].subckts.get(name) {
                return Some(id);
            }
            s = self.defs.scopes[i].parent;
        }
        None
    }

    /// Scope that defines the model `name`, as seen from frame `f`.
    fn model_scope(&self, f: &Frame, name: &str) -> Option<usize> {
        let mut s = Some(f.scope);
        while let Some(i) = s {
            if self.defs.scopes[i].models.contains_key(name) {
                return Some(i);
            }
            s = self.defs.scopes[i].parent;
        }
        None
    }

    /// Flattened key of model `name` as seen from frame `f`. The model is evaluated once
    /// per instance of its defining scope. Returns an empty key when it is not defined.
    fn model_ref(&mut self, f: &Rc<Frame>, name: &str, loc: &SourceLoc, element: &str) -> String {
        let defs = Rc::clone(&self.defs);
        let Some(owner) = self.model_scope(f, name) else {
            self.note(
                loc,
                element,
                format!("model {name}"),
                "model not defined".to_owned(),
            );
            return String::new();
        };
        // Frame of the defining scope on the caller chain.
        let mut def: Option<Rc<Frame>> = Some(Rc::clone(f));
        while let Some(d) = &def {
            if d.scope == owner {
                break;
            }
            def = d.caller.clone();
        }
        let level = def.as_ref().map_or(0, |d| d.params);
        let key = match &def {
            Some(d) if !d.path.is_empty() => format!("{}:{name}", d.path),
            _ => name.to_owned(),
        };
        if !self.out.models.contains_key(&key) {
            let md = &defs.scopes[owner].models[name];
            let mut fm = FlatModel {
                name: key.clone(),
                model_type: md.model_type.clone(),
                params: Vec::new(),
                loc: md.loc.clone(),
            };
            for (pk, pv) in &md.params {
                match self.eval(pv, level) {
                    Ok(v) => fm.params.push((pk.clone(), v)),
                    Err(e) => self.note(
                        &md.loc,
                        &key,
                        format!("model parameter {pk}"),
                        e.message().to_owned(),
                    ),
                }
            }
            self.out.models.insert(key.clone(), fm);
        }
        let mtype = self.out.models[&key].model_type.clone();
        if !model_type_supported(&mtype) && self.reported_models.insert(key.clone()) {
            self.note(
                loc,
                element,
                format!("model type {mtype}"),
                format!("model type not supported (model {key})"),
            );
        }
        key
    }

    /// Parse and fold the expression `text` of element `e` (flattened names). Errors are
    /// reported and leave `e.expr` empty.
    fn expression(&mut self, f: &Rc<Frame>, e: &mut FlatElement, text: &str, loc: &SourceLoc) {
        e.expr_text = text.to_owned();
        let res = {
            let r = Resolver {
                param: Some(Box::new(|n: &str| self.name(f.params, n))),
                node: Some(Box::new(move |n: &str| node_name(f, n))),
                device: Some(Box::new(move |n: &str| device_name(f, n))),
                constant_only: false,
                laplace: e.expr_key == "laplace",
            };
            let resolved = parse_expression(text).and_then(|x| resolve(&x, &r));
            if r.laplace {
                resolved // an error names the term as written
            } else {
                resolved.and_then(|x| fold(&x))
            }
        };
        match res {
            Ok(x) => e.expr = Some(x),
            Err(err) => {
                let msg = err.message().to_owned();
                let mut feature = "expression".to_owned();
                if let Some(q) = msg.find("unknown function '") {
                    let a = q + "unknown function '".len();
                    let end = msg[a..].find('\'').map_or(msg.len(), |rel| a + rel);
                    feature = format!("function {}", &msg[a..end]);
                }
                let name = e.name.clone();
                self.note(loc, &name, feature, msg);
            }
        }
    }

    /// Replace braces in the trailing tokens and store them as arguments.
    fn store_args(
        &mut self,
        f: &Rc<Frame>,
        e: &mut FlatElement,
        tok: &[&str],
        from: usize,
        loc: &SourceLoc,
    ) {
        for t in tok.iter().skip(from) {
            let name = e.name.clone();
            let v = self.value_token(f, t, loc, &name);
            e.args.push(v);
        }
    }

    /// Net of pin `k` of the element or instance `name` for the node `n`: outside of
    /// subcircuits the pad on the board, if its copper counts (LoHuWiKa#360).
    fn pad_node(&mut self, f: &Frame, name: &str, k: usize, n: &str) -> String {
        let net = node_name(f, n);
        if !f.path.is_empty() {
            return net;
        }
        let pin = NetPin {
            element: name.to_owned(),
            number: k + 1,
            sense: k >= 2 && name.starts_with(['e', 'g', 's']),
        };
        self.connections.push((net.clone(), pin));
        self.coils.pad(name, net)
    }

    /// Node names of tokens 1..=n (report when there are too few).
    fn nodes(
        &mut self,
        f: &Rc<Frame>,
        e: &mut FlatElement,
        tok: &[&str],
        n: usize,
        loc: &SourceLoc,
    ) {
        for (k, t) in tok.iter().skip(1).take(n).enumerate() {
            e.nodes.push(self.pad_node(f, &e.name, k, t));
            e.pins.push(pin_of(f, t));
        }
        if tok.len() <= n {
            let name = e.name.clone();
            self.note(
                loc,
                &name,
                "nodes".to_owned(),
                format!("too few nodes ({n} expected)"),
            );
        }
    }

    /// `key=expr` value of an element after `skip` words.
    fn keyed(
        &mut self,
        f: &Rc<Frame>,
        e: &mut FlatElement,
        text: &str,
        skip: usize,
        loc: &SourceLoc,
    ) {
        match keyed_expression(text, skip_words(text, skip)) {
            None => {
                let name = e.name.clone();
                self.note(
                    loc,
                    &name,
                    "value".to_owned(),
                    "expression of the form key=... expected".to_owned(),
                );
            }
            Some((key, ex)) => {
                e.expr_key = key;
                self.expression(f, e, &ex, loc);
            }
        }
    }

    /// Flatten one element line (not an `X` instance).
    fn element(&mut self, f: &Rc<Frame>, l: &Line) {
        let text = tokenize_line(&l.text);
        let tok: Vec<&str> = text.iter().map(String::as_str).collect();
        let Some(&local) = tok.first() else {
            return;
        };
        let kind = local.chars().next().unwrap_or(' ');
        if kind == 'x' {
            self.instance(f, l, &tok);
            return;
        }
        let mut e = FlatElement {
            kind,
            name: device_name(f, local),
            path: f.path.clone(),
            local_name: local.to_owned(),
            nodes: Vec::new(),
            pins: Vec::new(),
            model: String::new(),
            refs: Vec::new(),
            args: Vec::new(),
            expr_key: String::new(),
            expr_text: String::new(),
            expr: None,
            series_ohms: None,
            trace: false,
            loc: l.loc.clone(),
        };
        if !self.names.insert(e.name.clone()) {
            let name = e.name.clone();
            self.note(
                &l.loc,
                &name,
                "name".to_owned(),
                "duplicate element name after flattening".to_owned(),
            );
        }
        let loc = &l.loc;
        match kind {
            'r' | 'c' | 'l' | 'v' | 'i' => {
                self.nodes(f, &mut e, &tok, 2, loc);
                self.store_args(f, &mut e, &tok, 3, loc);
                if kind == 'l' {
                    let messages = &mut self.out.board;
                    if let Some(new) = self.coils.inductor(l, &e.args, self.boards, messages) {
                        (e.args, e.series_ohms) = (new.args, new.ohms);
                        if let Some(coil) = new.coil {
                            let element = e.name.clone();
                            self.used.push(Used { element, coil });
                        }
                    }
                }
            }
            'b' => {
                self.nodes(f, &mut e, &tok, 2, loc);
                self.keyed(f, &mut e, &l.text, 3, loc);
            }
            'e' | 'g' => {
                let kw = tok.get(3).copied().unwrap_or("");
                if matches!(kw, "value" | "vol" | "cur") {
                    self.nodes(f, &mut e, &tok, 2, loc);
                    self.keyed(f, &mut e, &l.text, 3, loc);
                } else if tok.get(5) == Some(&"laplace") {
                    self.nodes(f, &mut e, &tok, 4, loc);
                    self.keyed(f, &mut e, &l.text, 5, loc);
                } else if matches!(kw, "poly" | "table" | "laplace" | "freq") {
                    self.nodes(f, &mut e, &tok, 2, loc);
                    self.store_args(f, &mut e, &tok, 3, loc);
                    let name = e.name.clone();
                    self.note(
                        loc,
                        &name,
                        format!("{kind} {kw}"),
                        if kw == "laplace" {
                            "laplace needs four nets: <out+> <out-> <in+> <in-> laplace=<expr>"
                        } else {
                            "form not supported"
                        }
                        .to_owned(),
                    );
                } else {
                    self.nodes(f, &mut e, &tok, 4, loc);
                    self.store_args(f, &mut e, &tok, 5, loc);
                }
            }
            'f' | 'h' => {
                self.nodes(f, &mut e, &tok, 2, loc);
                if tok.get(3) == Some(&"poly") {
                    self.store_args(f, &mut e, &tok, 3, loc);
                    let name = e.name.clone();
                    self.note(
                        loc,
                        &name,
                        format!("{kind} poly"),
                        "form not supported".to_owned(),
                    );
                } else if let Some(d) = tok.get(3) {
                    e.refs.push(device_name(f, d));
                    self.store_args(f, &mut e, &tok, 4, loc);
                }
            }
            'd' => {
                self.nodes(f, &mut e, &tok, 2, loc);
                if let Some(m) = tok.get(3) {
                    let name = e.name.clone();
                    e.model = self.model_ref(f, m, loc, &name);
                }
                self.store_args(f, &mut e, &tok, 4, loc);
            }
            'q' | 'm' => {
                // Node count from the position of the model name (Q: 3-4, M: 3 (VDMOS) or 4).
                let mut mi = 0;
                for k in 4..=5 {
                    if let Some(t) = tok.get(k) {
                        if self.model_scope(f, t).is_some() {
                            mi = k;
                            break;
                        }
                    }
                }
                if mi == 0 {
                    let guess = if kind == 'q' { 4 } else { 5 };
                    self.nodes(f, &mut e, &tok, guess - 1, loc);
                    let name = e.name.clone();
                    self.note(
                        loc,
                        &name,
                        "model".to_owned(),
                        "no defined model found at position 4 or 5".to_owned(),
                    );
                    self.store_args(f, &mut e, &tok, guess, loc);
                } else {
                    self.nodes(f, &mut e, &tok, mi - 1, loc);
                    let name = e.name.clone();
                    e.model = self.model_ref(f, tok[mi], loc, &name);
                    self.store_args(f, &mut e, &tok, mi + 1, loc);
                }
            }
            's' => {
                self.nodes(f, &mut e, &tok, 4, loc);
                if let Some(m) = tok.get(5) {
                    let name = e.name.clone();
                    e.model = self.model_ref(f, m, loc, &name);
                }
                self.store_args(f, &mut e, &tok, 6, loc);
            }
            'w' => {
                self.nodes(f, &mut e, &tok, 2, loc);
                if let Some(d) = tok.get(3) {
                    e.refs.push(device_name(f, d));
                }
                if let Some(m) = tok.get(4) {
                    let name = e.name.clone();
                    e.model = self.model_ref(f, m, loc, &name);
                }
                self.store_args(f, &mut e, &tok, 5, loc);
                let name = e.name.clone();
                self.note(
                    loc,
                    &name,
                    "W".to_owned(),
                    "current-controlled switch is not supported".to_owned(),
                );
            }
            'k' => {
                // `K<name> <inductor>... <k>` (LoHuWiKa#331): every word but the last names an
                // inductor; the importer checks count and value.
                let last = tok.len().max(2) - 1;
                for t in &tok[1..last] {
                    e.refs.push(device_name(f, t));
                }
                self.store_args(f, &mut e, &tok, last, loc);
            }
            _ => {
                // J 3, T 4, O 4, U 3, Z 3 nodes; others unknown.
                let count = match kind {
                    'j' | 'u' | 'z' => Some(3),
                    't' | 'o' => Some(4),
                    _ => None,
                };
                match count {
                    Some(n) => {
                        self.nodes(f, &mut e, &tok, n, loc);
                        self.store_args(f, &mut e, &tok, n + 1, loc);
                    }
                    None => self.store_args(f, &mut e, &tok, 1, loc),
                }
                let name = e.name.clone();
                self.note(
                    loc,
                    &name,
                    kind.to_ascii_uppercase().to_string(),
                    "element type not supported".to_owned(),
                );
            }
        }
        self.out.elements.push(e);
    }

    /// Store the card `X<name> <node>... <part> [<param>=<value>]... [+|-<feature>]...` of a
    /// library part (LoHuWiKa#010).
    fn part_card(&mut self, f: &Rc<Frame>, l: &Line, iname: &str) {
        let (text, features) = split_switches(&l.text);
        let a = first_assignment(&text).unwrap_or(text.len());
        let (head, tail) = text.split_at(a);
        let tail = tail.strip_prefix("params:").unwrap_or(tail);
        let w = words(head);
        let (given, ok) = split_assignments(tail);
        if w.len() < 2 || !ok {
            self.note(
                &l.loc,
                iname,
                "X".to_owned(),
                format!("unreadable part instance: {}", l.text),
            );
            return;
        }
        if !self.names.insert(format!("x:{iname}")) {
            self.note(
                &l.loc,
                iname,
                "name".to_owned(),
                "duplicate instance name after flattening".to_owned(),
            );
        }
        let params = given
            .into_iter()
            .map(|(name, text)| CardParam {
                value: self
                    .eval(&text, f.params)
                    .map_err(|e| e.message().to_owned()),
                name,
                text,
            })
            .collect();
        let nodes = w[1..w.len() - 1].iter().enumerate();
        let nodes = nodes.map(|(k, n)| self.pad_node(f, iname, k, n)).collect();
        self.out.parts.push(PartCard {
            name: iname.to_owned(),
            part: w[w.len() - 1].to_owned(),
            nodes,
            pins: w[1..w.len() - 1].iter().map(|n| pin_of(f, n)).collect(),
            params,
            features,
            loc: l.loc.clone(),
        });
    }

    /// Expand a subcircuit instance `X`.
    fn instance(&mut self, f: &Rc<Frame>, l: &Line, tok: &[&str]) {
        let local = tok[0];
        let iname = if f.path.is_empty() {
            local.to_owned()
        } else {
            format!("{}.{local}", f.path)
        };
        let a = first_assignment(&l.text);
        let head = &l.text[..a.unwrap_or(l.text.len())];
        let tail = a.map_or("", |a| &l.text[a..]);
        let tail = tail.strip_prefix("params:").unwrap_or(tail);
        let w = words(head);
        if w.len() < 2 {
            self.note(
                &l.loc,
                &iname,
                "X".to_owned(),
                "subcircuit name missing".to_owned(),
            );
            return;
        }
        let mut sub = w[w.len() - 1];
        if self.parts {
            // `+feature` words may follow the name of a library part.
            let is_switch = |t: &&&str| t.starts_with(['+', '-']);
            sub = w.iter().rev().find(|t| !is_switch(t)).unwrap_or(&sub);
        }
        let Some(def_id) = self.find_subckt(f.scope, sub) else {
            if self.parts {
                self.part_card(f, l, &iname);
                return;
            }
            self.note(
                &l.loc,
                &iname,
                format!("subcircuit {sub}"),
                "subcircuit not defined".to_owned(),
            );
            return;
        };
        let defs = Rc::clone(&self.defs);
        let def = &defs.subckts[def_id];
        let nconn = w.len() - 2;
        if nconn != def.ports.len() {
            self.note(
                &l.loc,
                &iname,
                format!("subcircuit {sub}"),
                format!("connection count {nconn} instead of {}", def.ports.len()),
            );
            return;
        }
        if f.depth + 1 > self.opt.max_depth {
            self.note(
                &l.loc,
                &iname,
                format!("subcircuit {sub}"),
                "nesting depth exceeded".to_owned(),
            );
            return;
        }
        if !self.names.insert(format!("x:{iname}")) {
            self.note(
                &l.loc,
                &iname,
                "name".to_owned(),
                "duplicate instance name after flattening".to_owned(),
            );
        }
        self.out.pins.add_instance(&iname);
        let mut ports = BTreeMap::new();
        for (k, p) in def.ports.iter().enumerate() {
            let outer = pin_of(f, w[k + 1]);
            let net = self.pad_node(f, &iname, k, w[k + 1]);
            let pin = self.out.pins.add(&iname, p, &net, outer);
            ports.insert(p.clone(), (net, pin));
        }
        let nf = Rc::new(Frame {
            scope: def.body,
            path: iname.clone(),
            ports,
            params: self.params.len(),
            caller: Some(Rc::clone(f)),
            depth: f.depth + 1,
        });
        self.params.push(ParamFrame {
            parent: Some(f.params),
            values: BTreeMap::new(),
        });
        let (inst, ok) = split_assignments(tail);
        if !ok {
            self.note(
                &l.loc,
                &iname,
                "instance parameters".to_owned(),
                format!("unreadable parameter list: {tail}"),
            );
        }
        // With duplicate keys the first assignment wins (std::map construction).
        let mut given: BTreeMap<&str, &str> = BTreeMap::new();
        for (k, v) in &inst {
            given.entry(k.as_str()).or_insert(v.as_str());
        }
        let level = nf.params;
        for (key, default) in &def.defaults {
            let res = match given.get(key.as_str()) {
                Some(v) => self.eval(v, f.params),
                None => self.eval(default, level),
            };
            match res {
                Ok(v) => {
                    self.params[level].values.insert(key.clone(), v);
                }
                Err(e) => self.note(
                    &l.loc,
                    &iname,
                    format!("parameter {key}"),
                    e.message().to_owned(),
                ),
            }
        }
        for (key, _) in &inst {
            let declared = def.defaults.iter().any(|(d, _)| d == key);
            if declared {
                continue;
            }
            if key == "m" {
                self.note(
                    &l.loc,
                    &iname,
                    "instance multiplier m".to_owned(),
                    format!("m is not declared as a parameter of {sub}"),
                );
            } else {
                self.note(
                    &l.loc,
                    &iname,
                    format!("parameter {key}"),
                    format!("not declared in .subckt {sub}"),
                );
            }
        }
        let body = &defs.scopes[def.body];
        self.eval_params(&body.params, &body.param_locs, level, &iname);
        self.expand(&nf);
    }

    /// Expand all elements of frame `f`.
    fn expand(&mut self, f: &Rc<Frame>) {
        let defs = Rc::clone(&self.defs);
        let scope = &defs.scopes[f.scope];
        if f.scope != 0 {
            for l in &scope.directives {
                let first = words(&l.text).first().copied().unwrap_or("").to_owned();
                self.note(
                    &l.loc,
                    &f.path,
                    format!("directive {first} in .subckt"),
                    "directives inside subcircuits are not evaluated".to_owned(),
                );
            }
        }
        for l in &scope.elements {
            self.element(f, l);
        }
    }

    /// `.stim` (LoHuWiKa#012): the name and the rest of the line as written, with values for
    /// `{...}`. File names keep their case.
    fn stimulus(&mut self, l: &Line, top: &Rc<Frame>) {
        let name = ".stim";
        let rest = &l.orig[name.len().min(l.orig.len())..];
        let mut text = String::new();
        let mut quoted = false;
        let mut open = None;
        for (k, c) in rest.char_indices() {
            match (c, open) {
                ('"', None) => {
                    quoted = !quoted;
                    text.push(c);
                }
                ('{', None) if !quoted => open = Some(k),
                ('}', Some(start)) => {
                    let formula = rest[start..=k].to_ascii_lowercase();
                    text.push_str(&self.value_token(top, &formula, &l.loc, name));
                    open = None;
                }
                (_, Some(_)) => {}
                _ => text.push(c),
            }
        }
        if let Some(start) = open {
            // Without its end: refused as an argument.
            text.push_str(&rest[start..]);
        }
        self.out.directives.push(Directive {
            name: name.to_owned(),
            tokens: vec![name.to_owned(), text],
            text: l.text.clone(),
            loc: l.loc.clone(),
        });
    }

    /// The voltages of an `.ic` line also for the other pads of their nets (LoHuWiKa#360).
    fn spread(&self, tokens: &mut Vec<String>) {
        let mut more = Vec::new();
        for k in 1..tokens.len().saturating_sub(5) {
            let [v, open, net, close, eq, value] = &tokens[k..k + 6] else {
                continue;
            };
            if v == "v" && open == "(" && close == ")" && eq == "=" {
                for other in self.coils.others(net) {
                    more.extend([v, open, other, close, eq, value].map(String::clone));
                }
            }
        }
        tokens.extend(more);
    }

    /// The coupling of the coils of the board as `K` elements (LoHuWiKa#362).
    fn couplings(&mut self) {
        let all = self.coils.couplings(&self.used, &mut self.out.board);
        for (k, c) in all.into_iter().enumerate() {
            // `#`: no name of a netlist.
            let name = format!("k#{}", k + 1);
            self.out.elements.push(FlatElement {
                kind: 'k',
                path: String::new(),
                local_name: name.clone(),
                name,
                nodes: Vec::new(),
                pins: Vec::new(),
                model: String::new(),
                refs: c.inductors.to_vec(),
                args: vec![c.factor],
                expr_key: String::new(),
                expr_text: String::new(),
                expr: None,
                series_ohms: None,
                trace: false,
                loc: c.loc,
            });
        }
    }

    /// The traces of the board as inductors with their resistance (LoHuWiKa#360).
    fn traces(&mut self) {
        for t in std::mem::take(&mut self.coils.traces) {
            self.out.elements.push(FlatElement {
                kind: 'l',
                path: String::new(),
                local_name: t.name.clone(),
                name: t.name,
                nodes: t.nodes.to_vec(),
                pins: vec![None; 2],
                model: String::new(),
                refs: Vec::new(),
                args: vec![t.henries],
                expr_key: String::new(),
                expr_text: String::new(),
                expr: None,
                series_ohms: parse_spice_number(&t.ohms),
                trace: true,
                loc: t.loc,
            });
        }
    }

    /// Store a top-level directive (braces evaluated with the global parameters).
    fn directive(&mut self, l: &Line, top: &Rc<Frame>) {
        if first_word(&l.text) == ".stim" {
            return self.stimulus(l, top);
        }
        if first_word(&l.text) == ".board" {
            // A file name has no `{...}`.
            self.out.directives.push(Directive {
                name: ".board".to_owned(),
                tokens: vec![".board".to_owned()],
                text: l.text.clone(),
                loc: l.loc.clone(),
            });
            return;
        }
        let mut tokens = tokenize_line(&l.text);
        let name = tokens.first().cloned().unwrap_or_default();
        let formula = measured_expression(&tokens);
        for (k, t) in tokens.iter_mut().enumerate().skip(1) {
            let v = if formula == Some(k) {
                self.signal_expression(top, t.as_str(), &l.loc, &name)
            } else {
                self.value_token(top, t.as_str(), &l.loc, &name)
            };
            *t = v;
        }
        if name == ".ic" {
            self.spread(&mut tokens);
        }
        if !directive_known(&name) {
            self.note(
                &l.loc,
                &name,
                format!("directive {name}"),
                "directive not supported".to_owned(),
            );
        }
        self.out.directives.push(Directive {
            name,
            tokens,
            text: l.text.clone(),
            loc: l.loc.clone(),
        });
    }
}

/// Collect the definitions of a deck and flatten it: evaluate parameters, expand
/// subcircuits, parse expressions. Every problem is listed in [`FlatNetlist::report`].
///
/// ```
/// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
/// let deck = read_spice_text("t\n.param r=1k\nR1 a 0 {2*r}\n", ".", "x.cir", &ReadOptions::default());
/// let net = flatten(&deck, &FlattenOptions::default());
/// assert_eq!(net.elements[0].args, vec!["2000"]);
/// ```
pub fn flatten(deck: &Deck, opt: &FlattenOptions) -> FlatNetlist {
    flatten_at(deck, opt, false, &[], None)
}

/// [`flatten`] for a run with part libraries (LoHuWiKa#010): an `X` card whose last word is
/// no subcircuit goes to [`FlatNetlist::parts`]. Subcircuits of the netlist win over parts.
///
/// ```
/// use lohuwika_spice::netlist::{flatten_with_parts, read_spice_text, FlattenOptions, ReadOptions};
/// let deck = read_spice_text("t\nX1 a 0 generic_resistor resistance=2k\n", ".", "x", &ReadOptions::default());
/// let net = flatten_with_parts(&deck, &FlattenOptions::default());
/// assert_eq!(net.parts[0].part, "generic_resistor");
/// assert_eq!(net.parts[0].params[0].value, Ok(2000.0));
/// ```
pub fn flatten_with_parts(deck: &Deck, opt: &FlattenOptions) -> FlatNetlist {
    flatten_at(deck, opt, true, &[], None)
}

/// [`flatten`] or [`flatten_with_parts`] (`parts`) for one run of a `.step` (LoHuWiKa#062):
/// each `(name, value)` replaces the global `.param name` before the other global
/// parameters are evaluated, so parameters computed from it follow.
///
/// ```
/// use lohuwika_spice::netlist::{flatten_stepped, read_spice_text, FlattenOptions, ReadOptions};
/// let deck = read_spice_text("t\n.param r=1k\n.param g={2*r}\nR1 a 0 {g}\n", ".", "x",
///     &ReadOptions::default());
/// let net = flatten_stepped(&deck, &FlattenOptions::default(), false, &[("r".into(), 5.0)]);
/// assert_eq!(net.elements[0].args, vec!["10"]);
/// ```
pub fn flatten_stepped(
    deck: &Deck,
    opt: &FlattenOptions,
    parts: bool,
    values: &[(String, f64)],
) -> FlatNetlist {
    flatten_at(deck, opt, parts, values, None)
}

/// [`flatten_stepped`] at the circuit temperature `celsius` in degC, which wins over `.temp`
/// (LoHuWiKa#218); `None`: `.temp`, or 27.
///
/// ```
/// use lohuwika_spice::netlist::{flatten_at, read_spice_text, FlattenOptions, ReadOptions};
/// let deck = read_spice_text("t\nR1 a 0 {temper}\n.temp 50\n", ".", "x", &ReadOptions::default());
/// let r = |celsius| flatten_at(&deck, &FlattenOptions::default(), false, &[], celsius).elements[0].args[0].clone();
/// assert_eq!((r(None), r(Some(85.0))), ("50".to_owned(), "85".to_owned()));
/// ```
pub fn flatten_at(
    deck: &Deck,
    opt: &FlattenOptions,
    parts: bool,
    overrides: &[(String, f64)],
    celsius: Option<f64>,
) -> FlatNetlist {
    flattened(deck, opt, parts, overrides, celsius).out
}

/// What the lines of `deck` outside of subcircuits connect to which net, in their order.
pub(crate) fn connections(deck: &Deck) -> Vec<(String, NetPin)> {
    // Names of parts are no error here: `X` lines count without their library.
    flattened(deck, &FlattenOptions::default(), true, &[], None).connections
}

fn flattened(
    deck: &Deck,
    opt: &FlattenOptions,
    parts: bool,
    overrides: &[(String, f64)],
    celsius: Option<f64>,
) -> Flattener {
    let mut out = FlatNetlist {
        title: deck.title.clone(),
        files: deck.files.clone(),
        control: deck.control.clone(),
        report: deck.report.clone(),
        board: deck.coils.messages.clone(),
        ..FlatNetlist::default()
    };
    let defs = Rc::new(collect_definitions(deck, &mut out.report));
    // Also a malformed line, which is no entry of `deck.boards`.
    let board = deck.lines.iter().find(|l| first_word(&l.text) == ".board");
    let mut fl = Flattener {
        opt: *opt,
        out,
        defs: Rc::clone(&defs),
        params: vec![ParamFrame {
            parent: None,
            values: BTreeMap::new(),
        }],
        names: BTreeSet::new(),
        reported_models: BTreeSet::new(),
        parts,
        coils: deck.coils.clone(),
        used: Vec::new(),
        boards: board.is_some(),
        connections: Vec::new(),
    };
    if let (Some(board), false) = (board, deck.coils.resolved) {
        let text = "E1488: .board: this command does not read boards";
        fl.out.board.errors.push(Diagnostic::new(&board.loc, text));
    }
    let top_scope = &defs.scopes[0];
    let reported = fl.out.report.len();
    fl.out.temperature = celsius;
    fl.global_params(top_scope, overrides);
    if celsius.is_none() {
        let line = top_scope
            .directives
            .iter()
            .find(|l| first_word(&l.text) == ".temp");
        let given = line.and_then(|l| Some((l, fl.temperature_of(l)?)));
        if let Some((l, celsius)) = given {
            fl.out.temperature = Some(celsius);
            // The parameters may depend on `temper`.
            fl.out.report.truncate(reported);
            fl.params[0].values.clear();
            fl.global_params(top_scope, overrides);
            if fl.temperature_of(l) != Some(celsius) {
                fl.note(
                    &l.loc,
                    ".temp",
                    "directive .temp".to_owned(),
                    "the value depends on the temperature itself".to_owned(),
                );
            }
        }
    }
    fl.out.global_params = fl.params[0].values.clone();
    let top = Rc::new(Frame {
        scope: 0,
        path: String::new(),
        ports: BTreeMap::new(),
        params: 0,
        caller: None,
        depth: 0,
    });
    fl.expand(&top);
    fl.traces();
    fl.couplings();
    for l in &top_scope.directives {
        fl.directive(l, &top);
    }
    fl
}

/// Read and flatten a file in one call.
///
/// ```no_run
/// use lohuwika_spice::netlist::{load_spice_file, FlattenOptions, ReadOptions};
/// let net = load_spice_file("basic.cir", &ReadOptions::default(), &FlattenOptions::default());
/// println!("{} elements", net.elements.len());
/// ```
pub fn load_spice_file(
    path: &str,
    ropt: &crate::netlist::ReadOptions,
    fopt: &FlattenOptions,
) -> FlatNetlist {
    flatten(&super::read::read_spice_file(path, ropt), fopt)
}
