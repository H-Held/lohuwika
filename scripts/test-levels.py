#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Assign every Rust test of the workspace to a level, without building.

Levels: docs/TESTING.md, "Test levels". The source is read statically: module
tree, `use` paths, cfg attributes and the calls of every function.

Run: python3 scripts/test-levels.py [--root DIR] [--csv FILE]
     python3 scripts/test-levels.py --check CARGO_TEST_LOG [--platform NAME]

`--check` compares the test names with a `cargo test` log and ends with exit
code 1 on any difference.
"""

import argparse
import collections
import csv
import gc
import os
import re
import sys

LEVELS = ["unit", "int-lib", "int-cli", "e2e", "unclear", "doc"]
PLATFORMS = ["windows", "linux"]

# The functions that run a whole command line in the process: (crate, target
# kind, module path, name).
COMMAND_LINES = {
    ("lohuwika-cli", "lib", (), "run"),
    ("lohuwika-cli", "lib", (), "run_with_trace_env"),
    ("lohuwika-cli", "lib", (), "run_main"),
    ("lohuwika-libcheck", "bin", (), "run"),
    ("lohuwika-mcp", "lib", ("cli",), "main"),
}
# Runs a program only if it finds one: (crate, method). A test that names the
# program itself is seen by that; a test that switches the search off with
# `.lohuwika_bin = None` and `.path = None` starts nothing through it.
SEARCHES = {("lohuwika-mcp", "lohuwika_status")}
# An `#[ignore]` reason that names a program the test cannot run without.
EXTERNAL = re.compile(r"needs\b.*(KiCad|kicad-cli|lohuwika-emu|QEMU|C\+\+|browser)", re.I)

# --------------------------------------------------------------------------
# Tokens

# Most frequent first. `punct` must not eat the start of a comment or a string.
TOKEN = re.compile(
    r"""(\s*)(?:
    (?P<ident>(?![bcr]{1,2}[\#"']|r\#)[^\W\d]\w*)
    |(?P<punct>[(){}\[\],;.#$?@]|::|->|=>|[=!<>+*&|^%~:-])
    |(?P<line>//[^\n]*)
    |(?P<block>/\*)
    |(?P<str>[bc]?"(?:[^"\\]|\\(?:.|\n))*")
    |(?P<raw>[bc]?r(?P<hashes>\#*)"[\s\S]*?"(?P=hashes))
    |(?P<char>b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[^}]*\}|.)|[^\\'\n])')
    |(?P<life>'[A-Za-z_]\w*)
    |(?P<word>(?:r\#)?[^\W\d]\w*)
    |(?P<num>\d(?:\w|\.\d)*)
    |(?P<other>\S))""",
    re.X,
)
OPEN = {"(": ")", "[": "]", "{": "}"}


class Tok:
    __slots__ = ("kind", "text", "line", "sub")

    def __init__(self, kind, text, line, sub=None):
        self.kind, self.text, self.line, self.sub = kind, text, line, sub


def tokenize(text):
    """Token tree (groups for brackets) and the doc comment lines {line: text}."""
    root, docs = [], {}
    stack = [(None, root)]
    top, close = root, None
    line, pos, size = 1, 0, len(text)
    match = TOKEN.match
    while pos < size:
        m = match(text, pos)
        if m is None:
            break
        kind = m.lastgroup
        space, value = m.group(1, kind)
        if space:
            line += space.count("\n")
        pos = m.end()
        if kind == "punct":
            if value in "([{":
                group = Tok("group", value, line, [])
                top.append(group)
                top, close = group.sub, OPEN[value]
                stack.append((close, top))
            elif value == close:
                stack.pop()
                close, top = stack[-1]
            else:
                top.append(Tok("punct", value, line))
        elif kind == "ident":
            top.append(Tok("ident", value, line))
        elif kind == "line":
            if (value[:3] == "///" and value[:4] != "////") or value[:3] == "//!":
                docs[line] = value[3:]
        elif kind == "block":
            depth, end = 1, pos
            while depth and end < size:
                if text.startswith("/*", end):
                    depth, end = depth + 1, end + 2
                elif text.startswith("*/", end):
                    depth, end = depth - 1, end + 2
                else:
                    end += 1
            line += text.count("\n", pos, end)
            pos = end
        else:
            if kind in ("str", "raw"):
                top.append(Tok("str", value[value.index('"') + 1 : value.rindex('"')], line))
                line += value.count("\n")
            elif kind == "word":
                top.append(Tok("ident", value[2:] if value.startswith("r#") else value, line))
            else:
                top.append(Tok("punct" if kind == "other" else kind, value, line))
    return root, docs


# --------------------------------------------------------------------------
# Items


class Item:
    def __init__(self, kind, name, line, attrs, **more):
        self.kind, self.name, self.line, self.attrs = kind, name, line, attrs
        self.__dict__.update(more)


def is_(tok, text):
    return tok is not None and tok.kind in ("punct", "ident") and tok.text == text


def is_group(tok, opener):
    return tok is not None and tok.kind == "group" and tok.text == opener


def use_tree(toks, prefix, out):
    """`use` tree to [(alias, path)]; a glob has the alias `*`."""
    path, i = list(prefix), 0
    while i < len(toks):
        t = toks[i]
        if t.kind == "ident" and t.text == "as":
            out.append((toks[i + 1].text, path))
            return
        if t.kind == "ident":
            path.append(t.text)
        elif is_(t, "*"):
            out.append(("*", path))
            return
        elif is_group(t, "{"):
            part = []
            for x in t.sub + [Tok("punct", ",", 0)]:
                if is_(x, ","):
                    if part:
                        use_tree(part, path, out)
                    part = []
                else:
                    part.append(x)
            return
        i += 1
    if path and path[-1] == "self":
        path = path[:-1]
    if path:
        out.append((path[-1], path))


def parse_items(toks):
    items, attrs, inner = [], [], []
    i, n = 0, len(toks)

    def at(k):
        return toks[k] if k < n else None

    def find(k, test):
        while k < n and not test(toks[k]):
            k += 1
        return k

    while i < n:
        t = toks[i]
        if is_(t, "#"):
            bang = is_(at(i + 1), "!")
            g = at(i + 2 if bang else i + 1)
            if is_group(g, "["):
                (inner if bang else attrs).append(g.sub)
                i += 3 if bang else 2
                continue
        if t.kind != "ident":
            i += 1
            attrs = []
            continue
        word = t.text
        if word == "pub":
            i += 2 if is_group(at(i + 1), "(") else 1
            continue
        following = at(i + 1)
        if word in ("unsafe", "async", "default") or (word == "const" and is_(following, "fn")):
            i += 1
            continue
        if word == "extern" and following is not None and following.kind == "str":
            i += 2
            continue
        if word == "mod" and following is not None:
            body = at(i + 2)
            sub = parse_items(body.sub) if is_group(body, "{") else None
            items.append(Item("mod", following.text, t.line, attrs, sub=sub))
            i += 3
        elif word == "use":
            end = find(i, lambda x: is_(x, ";"))
            pairs = []
            use_tree(toks[i + 1 : end], [], pairs)
            items.append(Item("use", None, t.line, attrs, pairs=pairs))
            i = end + 1
        elif word == "fn" and following is not None:
            end = find(i + 2, lambda x: is_group(x, "{") or is_(x, ";"))
            body = at(end)
            sig = toks[i + 2 : end]
            tokens = sig + (body.sub if is_group(body, "{") else [])
            items.append(Item("fn", following.text, t.line, attrs, body=tokens))
            i = end + 1
        elif word in ("impl", "trait"):
            end = find(i + 1, lambda x: is_group(x, "{"))
            head, depth, name = toks[i + 1 : end], 0, None
            if word == "trait":
                name = head[0].text if head else "?"
            else:
                for x in head:
                    if is_(x, "<"):
                        depth += 1
                    elif is_(x, ">"):
                        depth -= 1
                    elif is_(x, "where"):
                        break
                    elif is_(x, "for") and depth == 0:
                        name = None
                    elif x.kind == "ident" and depth == 0 and x.text not in ("dyn", "mut"):
                        name = x.text
            body = at(end)
            sub = parse_items(body.sub) if body is not None else []
            written = self_type(head) if word == "impl" else name
            items.append(Item("impl", name or "?", t.line, attrs, sub=sub, written=written))
            i = end + 1
        elif word in ("struct", "enum", "union", "type") and following is not None and following.kind == "ident":
            end = find(i + 2, lambda x: is_(x, ";") or is_group(x, "{"))
            items.append(Item("type", following.text, t.line, attrs))
            i = end + 1
        elif word in ("const", "static") and following is not None:
            k = i + 2 if is_(following, "mut") else i + 1
            end = find(k, lambda x: is_(x, ";"))
            items.append(Item("const", toks[k].text, t.line, attrs, body=toks[k + 1 : end]))
            i = end + 1
        elif word == "macro_rules" and is_(following, "!"):
            items.append(Item("macro", at(i + 2).text, t.line, attrs, body=at(i + 3).sub))
            i += 4
        elif is_(following, "!") and at(i + 2) is not None and at(i + 2).kind == "group":
            items.append(Item("invoke", word, t.line, attrs, body=at(i + 2).sub))
            i += 3
        else:
            i += 1
            continue
        attrs = []
    if inner:
        items.insert(0, Item("inner", None, 0, inner))
    return items


def self_type(head):
    """The implementing type of an `impl` header as rustdoc writes it in names."""
    if head and is_(head[0], "<"):
        depth = 0
        for k, x in enumerate(head):
            depth += is_(x, "<") - is_(x, ">")
            if not depth:
                head = head[k + 1 :]
                break
    for k, x in enumerate(head):
        if is_(x, "for") and not (k + 1 < len(head) and is_(head[k + 1], "<")):
            head = head[k + 1 :]
            break
    out = ""
    for x in head:
        if is_(x, "where"):
            break
        if x.kind == "group":
            return out
        if out.endswith(",") or (x.kind == "ident" and out[-1:].isalnum()):
            out += " "
        out += x.text
    return out


def attr_name(attr):
    return attr[0].text if attr and attr[0].kind == "ident" else ""


def cfg_true(toks, platform):
    """Value of the inside of `cfg(...)` for a release test build."""
    if not toks:
        return True
    name = toks[0].text
    rest = toks[1] if len(toks) > 1 else None
    if rest is not None and rest.kind == "group":
        parts, part = [], []
        for x in rest.sub:
            if is_(x, ","):
                parts.append(part)
                part = []
            else:
                part.append(x)
        if part:
            parts.append(part)
        values = [cfg_true(p, platform) for p in parts]
        if name == "not":
            return not values[0]
        return any(values) if name == "any" else all(values)
    if is_(rest, "="):
        value = toks[2].text
        return value == {
            "target_os": platform,
            "target_family": "windows" if platform == "windows" else "unix",
            "target_arch": "x86_64",
            "target_pointer_width": "64",
            "target_env": "gnu",
        }.get(name)
    return name == "test" or name == ("windows" if platform == "windows" else "unix")


def enabled(attrs, platform):
    return all(
        cfg_true(a[1].sub, platform) for a in attrs if attr_name(a) == "cfg" and len(a) > 1
    )


def ignore_reason(attrs):
    for a in attrs:
        if attr_name(a) == "ignore":
            return next((x.text for x in a if x.kind == "str"), "")
    return None


# --------------------------------------------------------------------------
# Targets and module trees


class Fn:
    def __init__(self, crate, name, body, module, impl, product, line):
        self.crate, self.name, self.body, self.module = crate, name, body, module
        self.impl, self.product, self.line = impl, product, line
        self.direct = {}  # flag -> reason
        self.sure = {}
        self.maybe = {}
        self.lib = product
        self.edges = []  # (candidates, description)


class Module:
    def __init__(self, target, path, parent, file, product):
        self.target, self.path, self.parent, self.file = target, path, parent, file
        self.product = product
        self.fns = collections.defaultdict(list)
        self.types = set()
        self.methods = collections.defaultdict(list)  # (type, name)
        self.mods = {}
        self.uses = {}
        self.globs = []
        self.macros = {}


class Target:
    def __init__(self, crate, kind, name, source):
        self.crate, self.kind, self.name, self.source = crate, kind, name, source
        self.root = None
        self.tests = []  # (name, Fn, ignore reason)
        self.files = {}  # file -> identifiers used in it
        self.docs = []  # (item path, file, line, words of the fence)
        self.members = collections.defaultdict(list)  # (type, name)


class Workspace:
    def __init__(self, root):
        self.root = os.path.abspath(root)
        self.cache = {}
        self.bodies = {}
        self.fixture_bodies = {}
        self.crates = {}
        crates = os.path.join(self.root, "crates")
        for name in sorted(os.listdir(crates)):
            manifest = os.path.join(crates, name, "Cargo.toml")
            if os.path.isfile(manifest):
                self.crates[name] = self.targets_of(os.path.join(crates, name), manifest)

    def read(self, path):
        if path not in self.cache:
            with open(path, encoding="utf-8") as f:
                toks, docs = tokenize(f.read())
            self.cache[path] = (parse_items(toks), docs, identifiers(toks))
        return self.cache[path]

    def targets_of(self, folder, manifest):
        with open(manifest, encoding="utf-8") as f:
            text = f.read()
        package = re.search(r'^\s*name\s*=\s*"([^"]+)"', text, re.M).group(1)
        out, bins = [], {}
        for section in re.findall(r"^\[\[bin\]\](.*?)(?=^\[|\Z)", text, re.M | re.S):
            n = re.search(r'^name\s*=\s*"([^"]+)"', section, re.M)
            p = re.search(r'^path\s*=\s*"([^"]+)"', section, re.M)
            if n:
                bins[p.group(1) if p else "src/bin/%s.rs" % n.group(1)] = n.group(1)
        if os.path.isfile(os.path.join(folder, "src/lib.rs")):
            out.append((package, "lib", package.replace("-", "_"), "src/lib.rs"))
        if os.path.isfile(os.path.join(folder, "src/main.rs")) and "src/main.rs" not in bins:
            bins["src/main.rs"] = package
        for path, name in sorted(bins.items()):
            out.append((package, "bin", name, path))
        # `[[test]]` entries; with `autotests = false` they are the only test targets.
        listed = set()
        for section in re.findall(r"^\[\[test\]\](.*?)(?=^\[|\Z)", text, re.M | re.S):
            n = re.search(r'^name\s*=\s*"([^"]+)"', section, re.M)
            p = re.search(r'^path\s*=\s*"([^"]+)"', section, re.M)
            if n:
                source = p.group(1) if p else "tests/%s.rs" % n.group(1)
                out.append((package, "test", n.group(1), source))
                listed.add(source)
        tests = os.path.join(folder, "tests")
        auto = not re.search(r"^autotests\s*=\s*false\b", text, re.M)
        if auto and os.path.isdir(tests):
            for entry in sorted(os.listdir(tests)):
                if entry.endswith(".rs"):
                    if "tests/" + entry not in listed:
                        out.append((package, "test", entry[:-3], "tests/" + entry))
                elif os.path.isfile(os.path.join(tests, entry, "main.rs")):
                    out.append((package, "test", entry, "tests/%s/main.rs" % entry))
        return out

    # -- module tree -------------------------------------------------------

    def load(self, platform):
        self.platform = platform
        self.fns, self.targets, self.libs = [], [], {}
        for crate, targets in self.crates.items():
            for package, kind, name, source in targets:
                target = Target(package, kind, name, source)
                path = os.path.join(self.root, "crates", crate, source)
                target.root = Module(target, (), None, path, kind != "test")
                self.fill_file(target.root, path, os.path.dirname(path))
                self.targets.append(target)
                if kind == "lib":
                    self.libs[name] = target
        self.methods = collections.defaultdict(list)
        for target in self.targets:
            for module in walk(target.root):
                for (type_name, name), fns in module.methods.items():
                    target.members[type_name, name].extend(fns)
                    self.methods[name].extend((type_name, f, target) for f in fns)
        self.link()

    def fill_file(self, module, path, child_dir):
        items, docs, idents = self.read(path)
        if any(i.kind == "inner" and not enabled(i.attrs, self.platform) for i in items):
            return
        target = module.target
        target.files.setdefault(path, set()).update(idents)
        self.fill(module, items, path, child_dir)
        if target.kind == "lib":
            self.collect_docs(module, items, docs, path)

    def fill(self, module, items, path, child_dir):
        target = module.target
        for item in items:
            if item.kind == "inner":
                continue
            if not enabled(item.attrs, self.platform):
                continue
            test_only = any(
                attr_name(a) == "cfg" and any(x == "test" for x in identifiers(a[1:]))
                for a in item.attrs
            )
            if item.kind == "mod":
                self.fill_mod(module, item, path, child_dir, test_only)
            elif item.kind == "use":
                for alias, full in item.pairs:
                    if alias == "*":
                        module.globs.append(full)
                    else:
                        module.uses[alias] = full
            elif item.kind in ("fn", "const"):
                fn = self.new_fn(module, item, None, test_only)
                module.fns[item.name].append(fn)
                if any(attr_name(a) == "test" for a in item.attrs):
                    name = "::".join(module.path + (item.name,))
                    fn.product = fn.lib = False
                    target.tests.append((name, fn, ignore_reason(item.attrs)))
            elif item.kind == "type":
                module.types.add(item.name)
            elif item.kind == "impl":
                for sub in item.sub:
                    if sub.kind in ("fn", "const") and enabled(sub.attrs, self.platform):
                        fn = self.new_fn(module, sub, item.name, test_only)
                        module.methods[(item.name, sub.name)].append(fn)
            elif item.kind == "macro":
                module.macros[item.name] = self.new_fn(module, item, None, test_only)
            elif item.kind == "invoke":
                self.invoke(module, item, path, child_dir)

    def new_fn(self, module, item, impl, test_only):
        product = module.product and not test_only
        fn = Fn(module.target.crate, item.name, item.body, module, impl, product, item.line)
        self.fns.append(fn)
        return fn

    def fill_mod(self, module, item, path, child_dir, test_only):
        sub = Module(module.target, module.path + (item.name,), module, path, module.product and not test_only)
        module.mods[item.name] = sub
        if item.sub is not None:
            inner = next((x for x in item.sub if x.kind == "inner"), None)
            if inner is None or enabled(inner.attrs, self.platform):
                self.fill(sub, item.sub, path, os.path.join(child_dir, item.name))
            return
        explicit = next(
            (x.text for a in item.attrs if attr_name(a) == "path" for x in a if x.kind == "str"), None
        )
        if explicit:
            candidates = [os.path.join(os.path.dirname(path), explicit)]
        else:
            candidates = [
                os.path.join(child_dir, item.name + ".rs"),
                os.path.join(child_dir, item.name, "mod.rs"),
            ]
        for file in map(os.path.normpath, candidates):
            if os.path.isfile(file):
                folder = os.path.dirname(file)
                if os.path.basename(file) != "mod.rs" and not explicit:
                    folder = os.path.join(folder, item.name)
                sub.file = file
                self.fill_file(sub, file, folder)
                return

    def invoke(self, module, item, path, child_dir):
        """Macros that make tests: local `macro_rules!` and the fixture include."""
        target = module.target
        if item.name == "include" and "fixture_tests" in "".join(strings(item.body)):
            self.fixtures(module)
            return
        owner, macro = module, None
        while owner is not None and macro is None:
            macro, owner = owner.macros.get(item.name), owner.parent
        if macro is None:
            return
        found = []
        macro_tests(macro.body, found)
        arguments = [t for t in item.body if t.kind == "ident"]
        for variable, body, attrs in found:
            names = [t.text for t in arguments] if variable else [body[0]]
            for name in names:
                fn = Fn(target.crate, name, body[1], module, None, False, item.line)
                self.fns.append(fn)
                module.fns[name].append(fn)
                target.tests.append(("::".join(module.path + (name,)), fn, ignore_reason(attrs)))

    def fixtures(self, module):
        """The tests that build.rs of lohuwika-libcheck makes from library/tests."""
        base = os.path.join(self.root, "library", "tests")
        made = []
        valid = os.path.join(base, "valid")
        if os.path.isdir(valid):
            for e in sorted(os.listdir(valid)):
                if e.endswith(".toml") or (os.path.isdir(os.path.join(valid, e)) and e != "data"):
                    made.append(("valid_" + (e[:-5] if e.endswith(".toml") else e), "check_valid"))
        invalid = os.path.join(base, "invalid")
        if os.path.isdir(invalid):
            for e in sorted(os.listdir(invalid)):
                if e.endswith(".expected"):
                    made.append(("invalid_" + e[:-9], "check_expected"))
        for raw, helper in made:
            name = re.sub(r"[^A-Za-z0-9_]", "_", raw).lower()
            body = self.fixture_bodies.get(helper)
            if body is None:
                body = self.fixture_bodies[helper] = tokenize("crate::common::%s();" % helper)[0]
            fn = Fn(module.target.crate, name, body, module, None, False, 0)
            self.fns.append(fn)
            module.fns[name].append(fn)
            module.target.tests.append((name, fn, None))

    def collect_docs(self, module, items, docs, path):
        """Rust code fences of the doc comments of one file, as rustdoc names them."""
        if not docs:
            return
        # (first line, path) of every item of the file
        owners = []

        def visit(items, prefix):
            for item in items:
                if item.kind == "inner" or item.name is None:
                    continue
                first = min([item.line] + [a[0].line for a in item.attrs if a])
                if not enabled(item.attrs, self.platform):
                    owners.append((first, None, item.line))
                    continue
                if item.kind == "impl":
                    owners.append((first, prefix + (item.written,), item.line))
                    visit(item.sub, prefix + (item.written,))
                else:
                    owners.append((first, prefix + (item.name,), item.line))
                    if item.kind == "mod" and item.sub is not None:
                        visit(item.sub, prefix + (item.name,))

        visit(items, module.path)
        owners.sort(key=lambda o: o[0])
        with open(path, encoding="utf-8") as f:
            lines = f.read().split("\n")
        fence = None
        for number in sorted(docs):
            text = docs[number].strip()
            if fence:
                if text.startswith(fence) and not text.strip(fence[0]):
                    fence = None
                continue
            m = re.match(r"(`{3,}|~{3,})\s*(.*)$", text)
            if not m:
                continue
            fence = m.group(1)
            words = [w for w in re.split(r"[,\s]+", m.group(2)) if w]
            rust = {"rust", "no_run", "ignore", "should_panic", "compile_fail", "test_harness"}
            if not all(w in rust or w.startswith("edition") for w in words):
                continue
            if lines[number - 1].lstrip().startswith("//!"):
                name = module.path
            else:
                name = next((o[1] for o in owners if o[0] > number), None)
                if name is None:
                    name = self.member_path(owners, number, module.path)
                    if name is None:
                        continue
            module.target.docs.append(("::".join(name), path, number, words))

    def member_path(self, owners, number, fallback):
        """Doc of a field or variant: the item it is in."""
        before = [o for o in owners if o[2] < number]
        return before[-1][1] if before else fallback

    # -- calls -------------------------------------------------------------

    def resolve(self, module, path, impl=None, local=None, depth=0):
        """(functions, reaches a product crate) for a path used in `module`."""
        if depth > 12 or not path:
            return [], False
        head, rest = path[0], path[1:]
        if local and head in local:
            return self.resolve(module, local[head] + rest, impl, None, depth + 1)
        if head == "Self" and impl:
            return self.member(module, impl, rest), False
        if head == "crate":
            return self.descend(module.target.root, rest, depth)
        if head == "self":
            return self.descend(module, rest, depth)
        if head == "super":
            return self.descend(module.parent or module, rest, depth)
        if head in module.uses and module.uses[head] != path[:1]:
            return self.resolve(module, module.uses[head] + rest, impl, None, depth + 1)
        if head in module.mods or head in module.fns or head in module.types:
            return self.descend(module, path, depth)
        if head in self.libs:
            fns, _ = self.descend(self.libs[head].root, rest, depth)
            return fns, True
        for glob in module.globs:
            fns, lib = self.resolve(module, glob + path, impl, None, depth + 4)
            if fns or lib:
                return fns, lib
        return [], False

    def descend(self, module, path, depth):
        lib = module.target.kind == "lib"
        if not path:
            return [], lib
        head, rest = path[0], path[1:]
        if not rest and head in module.fns:
            return module.fns[head], lib
        if rest and head in module.mods:
            return self.descend(module.mods[head], rest, depth + 1)
        if head in module.types:
            return self.member(module, head, rest), lib
        if head in module.uses and depth < 12:
            fns, other = self.resolve(module, module.uses[head] + rest, None, None, depth + 1)
            return fns, lib or other
        for glob in module.globs:
            if depth < 12:
                fns, other = self.resolve(module, glob + path, None, None, depth + 4)
                if fns:
                    return fns, lib or other
        return [], False

    def member(self, module, type_name, rest):
        """Associated function: the impl blocks of the type in its own crate."""
        if len(rest) != 1:
            return []
        return module.target.members.get((type_name, rest[0]), [])

    def method_candidates(self, fn, name, receiver):
        """Methods a `.name()` call can reach. `receiver` is its type, if the source shows it."""
        if receiver:  # the type of this target, else of a library
            of_type = [(f, t) for name_, f, t in self.methods.get(name, []) if name_ == receiver]
            own_type = [f for f, t in of_type if t is fn.module.target]
            return own_type or [f for f, t in of_type if t.kind == "lib"]
        module = fn.module
        while module is not None:  # a type of this or an outer module of the file
            local = [f for (_, m), fns in module.methods.items() if m == name for f in fns]
            if local:
                return local
            module = module.parent if module.parent and module.parent.file == fn.module.file else None
        used = fn.module.target.files.get(fn.module.file, set())
        out = []
        for type_name, candidate, target in self.methods.get(name, []):
            if target is fn.module.target and not target.root.product:
                out.append(candidate)
            elif type_name in used and (target is fn.module.target or target.kind == "lib"):
                out.append(candidate)
        return out

    def link(self):
        """Direct marks and call edges of every function, then the fixpoint."""
        command_lines = set()
        for target in self.targets:
            for module in walk(target.root):
                for name, fns in module.fns.items():
                    if (target.crate, target.kind, module.path, name) in COMMAND_LINES:
                        command_lines.update(map(id, fns))
        # Product code of a crate without a command line and without `Command` cannot
        # reach either; its calls need no reading (it counts as product code anyway).
        roots = {key[0] for key in COMMAND_LINES}
        for target in self.targets:
            if target.kind != "test" and any("Command" in words for words in target.files.values()):
                roots.add(target.crate)
        for fn in self.fns:
            if not fn.product or fn.crate in roots:
                self.scan(fn)
        for fn in self.fns:
            if id(fn) in command_lines:
                fn.direct["cli"] = "is the command line"
                # Its arguments choose the command, and the source does not show which one runs.
                # Few commands of lohuwika can start a program (`layout --apply`): not a mark of all.
                if fn.crate == "lohuwika-cli":
                    fn.edges = []
            fn.sure = dict(fn.direct)
        users = collections.defaultdict(list)  # function -> (caller, candidates, via)
        for fn in self.fns:
            for candidates, via, guessed in fn.edges:
                for c in candidates:
                    users[id(c)].append((fn, candidates, via, guessed))
        searching = [f for f in self.fns if (f.crate, f.name) in SEARCHES]
        queue = [f for f in self.fns if f.lib or f.sure or f.maybe] + searching
        while queue:
            for fn, candidates, via, guessed in users.get(id(queue.pop()), ()):
                if self.spread(fn, candidates, via, guessed):
                    queue.append(fn)

    def spread(self, fn, candidates, via, guessed):
        """Take over the marks of one call. True if the caller got a new one."""
        changed = False
        if not fn.lib and not guessed:
            for c in candidates:
                if c.lib:
                    fn.lib = changed = True
                    break
        if any((c.crate, c.name) in SEARCHES for c in candidates):
            if "search" in fn.sure:
                return changed
            fn.sure["search"] = via
            return True
        for flag in ("spawn", "cli", "search", "off"):
            if flag in fn.sure:
                continue
            sure = [c for c in candidates if flag in c.sure]
            if sure and len(sure) == len(candidates):
                fn.sure[flag] = "%s: %s" % (via, sure[0].sure[flag])
                changed = True
            elif flag not in fn.maybe and (sure or any(flag in c.maybe for c in candidates)):
                fn.maybe[flag] = "%s: maybe" % via
                changed = True
        return changed

    def scan(self, fn):
        local, bound, types, events = self.body(fn.body)
        module = fn.module

        def edge(candidates, via, method=False):
            candidates = [c for c in candidates if c is not fn]
            if candidates:
                fn.edges.append((candidates, via, method))

        def external(path):
            full = path
            for _ in range(4):
                alias = local.get(full[0]) or module.uses.get(full[0])
                if not alias or alias == full[:1]:
                    break
                full = alias + full[1:]
            return full

        for event in events:
            kind = event[0]
            if kind == "no-search":
                fn.direct["off"] = "lohuwika search switched off"
            elif kind == "env":
                fn.direct["spawn"] = 'env!("%s")' % event[1]
            elif kind == "macro":
                owner = module
                while owner is not None:
                    if event[1] in owner.macros:
                        edge([owner.macros[event[1]]], event[1] + "!")
                        break
                    owner = owner.parent
            elif kind == "method":
                _, name, value = event
                receiver = fn.impl if value == "self" else types.get(value[1:]) if value[:1] == "$" else value
                edge(self.method_candidates(fn, name, receiver), "." + name, not receiver)
            else:
                _, path, call, value = event
                if call and external(path)[-2:] == ["Command", "new"]:
                    if not self.resolve(module, path, fn.impl, local)[0]:
                        fn.direct["spawn"] = "Command::new"
                if len(path) > 1 or call or path[0][0].isupper() or (value and path[0] not in bound):
                    fns, lib = self.resolve(module, path, fn.impl, local)
                    if lib:
                        fn.lib = True
                    edge(fns, "::".join(path))

    def body(self, toks):
        """What one body says, the same for every platform."""
        found = self.bodies.get(id(toks))
        if found is None:
            local, bound, events = {}, set(), []
            local_bindings(toks, local, bound)
            references(toks, events)
            if switches_off(toks, "lohuwika_bin") and switches_off(toks, "path"):
                events.append(("no-search",))
            found = self.bodies[id(toks)] = (local, bound, variable_types(toks), events)
        return found


def references(toks, events):
    """Every `env!`, macro, method call and path of a body, in order."""
    i, n = 0, len(toks)
    while i < n:
        t = toks[i]
        kind = t.kind
        if kind != "ident":
            if kind == "group":
                references(t.sub, events)
            i += 1
            continue
        before = toks[i - 1] if i else None
        path, j = [t.text], i + 1
        while j + 1 < n and toks[j].text == "::" and toks[j + 1].kind == "ident":
            path.append(toks[j + 1].text)
            j += 2
        k = j
        if k + 1 < n and toks[k].text == "::" and toks[k + 1].text == "<":
            depth, k = 1, k + 2
            while k < n and depth:
                depth += (toks[k].text == "<") - (toks[k].text == ">")
                k += 1
        after = toks[k] if k < n else None
        mark = None if after is None or after.kind not in ("punct", "group") else after.text
        if mark == "!" and k + 1 < n and toks[k + 1].kind == "group":
            text = "".join(strings(toks[k + 1].sub))
            if path == ["env"] and text.startswith("CARGO_BIN_EXE_"):
                events.append(("env", text))
            events.append(("macro", path[-1]))
        elif before is not None and before.text == "." and before.kind == "punct":
            if mark == "(" and after.kind == "group":
                events.append(("method", path[0], receiver(toks, i)))
        else:
            call = mark == "(" and after.kind == "group"
            value = (before is None or before.text in ("(", ",", "=", "&", "|")) and (
                after is None or after.text in (",", ")", ";", ".")
            )
            events.append(("path", path, call, value))
        i = max(j, i + 1)


def switches_off(toks, field):
    """True if the body says `.field = None`."""
    return any(
        (t.kind == "group" and switches_off(t.sub, field))
        or (
            t.text == field
            and 0 < i < len(toks) - 2
            and toks[i - 1].text == "."
            and toks[i + 1].text == "="
            and toks[i + 2].text == "None"
        )
        for i, t in enumerate(toks)
    )


def walk(module):
    yield module
    for sub in module.mods.values():
        yield from walk(sub)


def identifiers(toks):
    out = set()
    for t in toks:
        if isinstance(t, list):
            out |= identifiers(t)
        elif t.kind == "group":
            out |= identifiers(t.sub)
        elif t.kind == "ident":
            out.add(t.text)
    return out


def strings(toks):
    for t in toks:
        if t.kind == "group":
            yield from strings(t.sub)
        elif t.kind == "str":
            yield t.text


def local_bindings(toks, uses, bound):
    """`use` declarations and variable names inside a body."""
    for i, t in enumerate(toks):
        if t.kind == "group":
            local_bindings(t.sub, uses, bound)
        elif is_(t, "use"):
            end = i
            while end < len(toks) and not is_(toks[end], ";"):
                end += 1
            pairs = []
            use_tree(toks[i + 1 : end], [], pairs)
            uses.update((a, p) for a, p in pairs if a != "*")
        elif is_(t, "let") or is_(t, "for"):
            j = i + 1
            while j < len(toks) and not (is_(toks[j], "=") or is_(toks[j], ";") or is_(toks[j], "in")):
                bound.update(identifiers([toks[j]]))
                j += 1
        elif is_(t, ":") and i and toks[i - 1].kind == "ident":
            bound.add(toks[i - 1].text)


def constructed(path):
    """`Type` of `Type(..)`, `Type { .. }` or `Type::new(..)`."""
    for part in (path[-1:], path[-2:-1]):
        if part and part[0][0].isupper():
            return part[0]
    return None


def variable_types(toks, out=None):
    """{variable: type} from `let v = Type::..` and `v: &Type`; None if it differs."""
    out = {} if out is None else out

    def note(name, type_name):
        out[name] = type_name if out.get(name, type_name) == type_name else None

    for i, t in enumerate(toks):
        if t.kind == "group":
            variable_types(t.sub, out)
            continue
        if is_(t, "=") and i and toks[i - 1].kind == "ident":
            j = i - 2
            if j >= 0 and is_(toks[j], "mut"):
                j -= 1
            if j >= 0 and is_(toks[j], "let"):
                path, k = [], i + 1
                while k < len(toks) and (toks[k].kind == "ident" or is_(toks[k], "::")):
                    if toks[k].kind == "ident":
                        path.append(toks[k].text)
                    k += 1
                found = constructed(path)
                if path and found:
                    note(toks[i - 1].text, found)
        elif is_(t, ":") and i and toks[i - 1].kind == "ident":
            k = i + 1
            while k < len(toks) and (toks[k].kind == "life" or is_(toks[k], "&") or is_(toks[k], "mut")):
                k += 1
            if k < len(toks) and toks[k].kind == "ident" and toks[k].text[0].isupper():
                note(toks[i - 1].text, toks[k].text)
    return out


def receiver(toks, i):
    """Value before `.method` at toks[i]: `self`, `$variable`, a type or ""."""
    if i < 2:
        return ""
    value = toks[i - 2]
    if value.kind == "ident":
        if i >= 3 and is_(toks[i - 3], "."):
            return ""
        return "self" if value.text == "self" else "$" + value.text
    if value.kind == "group" and value.text in "({":
        path, k = [], i - 3
        while k >= 0 and toks[k].kind == "ident":
            path.insert(0, toks[k].text)
            if k < 2 or not is_(toks[k - 1], "::"):
                break
            k -= 2
        if path and not (k >= 1 and is_(toks[k - 1], ".")):
            return constructed(path) or ""
    return ""


def macro_tests(toks, found):
    """(name is a variable, (name, body), attributes) of each `#[test] fn` in a macro."""
    attrs = []
    for i, t in enumerate(toks):
        if t.kind == "group":
            if is_group(t, "[") and i and is_(toks[i - 1], "#"):
                attrs.append(t.sub)
            else:
                macro_tests(t.sub, found)
        elif is_(t, "fn") and any(attr_name(a) == "test" for a in attrs):
            variable = is_(toks[i + 1], "$")
            name = toks[i + 2 if variable else i + 1].text
            body = next((x for x in toks[i:] if is_group(x, "{")), None)
            found.append((variable, (name, body.sub if body else []), attrs))
            attrs = []


# --------------------------------------------------------------------------
# Result


def level_of(target, fn, ignored):
    if "spawn" in fn.sure:
        return "e2e", fn.sure["spawn"]
    if ignored and EXTERNAL.search(ignored):
        return "e2e", "ignore reason: " + ignored
    if "spawn" in fn.maybe:
        return "unclear", "starts a program? " + fn.maybe["spawn"]
    if ("search" in fn.sure or "search" in fn.maybe) and "off" not in fn.sure:
        reason = fn.sure.get("search") or fn.maybe["search"]
        return "unclear", "starts the lohuwika found on this machine? " + reason
    if "cli" in fn.sure:
        return "int-cli", fn.sure["cli"]
    if "cli" in fn.maybe:
        return "unclear", "command line? " + fn.maybe["cli"]
    if target.kind != "test":
        return "unit", "test in src/"
    if not fn.lib:
        return "unit", "test helper only, no product code"
    return "int-lib", "calls product code"


def collect(workspace, platforms):
    """{(crate, target source, name): row} over the platforms."""
    rows = {}

    def add(key, level, reason, ignored, platform):
        row = rows.get(key)
        if row is None:
            rows[key] = {"level": level, "reason": reason, "ignored": ignored, "platforms": [platform]}
            return
        row["platforms"].append(platform)
        rank = ["doc", "unit", "int-lib", "int-cli", "unclear", "e2e"]
        if rank.index(level) > rank.index(row["level"]):
            row.update(level=level, reason="on %s: %s" % (platform, reason))

    for platform in platforms:
        workspace.load(platform)
        for target in workspace.targets:
            for name, fn, ignored in target.tests:
                level, reason = level_of(target, fn, ignored)
                add((target.crate, target.source, name), level, reason, ignored is not None, platform)
            for item, path, line, words in target.docs:
                source = os.path.relpath(path, workspace.root).replace(os.sep, "/")
                name = "%s - %s(line %d)" % (source, item + " " if item else "", line)
                add((target.crate, "doc", name), "doc", "doc test", "ignore" in words, platform)
    return rows


def print_table(rows, platforms, out):
    counts = collections.Counter((k[0], r["level"]) for k, r in rows.items())
    crates = sorted({k[0] for k in rows})
    line = "%-20s" + "%9s" * (len(LEVELS) + 1)
    print(line % tuple(["crate"] + LEVELS + ["total"]), file=out)
    for crate in crates + ["total"]:
        cells = [
            sum(counts[c, level] for c in (crates if crate == "total" else [crate])) for level in LEVELS
        ]
        print(line % tuple([crate] + cells + [sum(cells)]), file=out)
    for platform in platforms:
        part = collections.Counter(r["level"] for r in rows.values() if platform in r["platforms"])
        ignored = sum(1 for r in rows.values() if platform in r["platforms"] and r["ignored"])
        cells = [part[level] for level in LEVELS]
        print(line % tuple(["only " + platform + " build"] + cells + [sum(cells)]), file=out)
        print("  of these ignored: %d" % ignored, file=out)


def write_csv(rows, path):
    with open(path, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["crate", "target", "test", "level", "ignored", "platforms", "reason"])
        for key in sorted(rows):
            r = rows[key]
            w.writerow(
                list(key)
                + [r["level"], "yes" if r["ignored"] else "no", "+".join(r["platforms"]), r["reason"]]
            )


# --------------------------------------------------------------------------
# --check

RUNNING = re.compile(r"^\s*Running (?:unittests )?(\S+\.rs) \((.*)\)\s*$")
DOCTESTS = re.compile(r"^\s*Doc-tests (\S+)")
TEST = re.compile(r"^test (.+?) \.\.\.(?:\s|$)")


def read_log(path):
    """[(source or 'doc', binary path, names)] and the platform of the log."""
    sections, platform, current = [], None, None
    with open(path, "rb") as f:
        data = f.read()
    encoding = "utf-16" if data[:2] in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig"
    for line in data.decode(encoding, errors="replace").splitlines():
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        m = RUNNING.match(line)
        if m:
            platform = platform or ("windows" if ".exe" in m.group(2) else "linux")
            current = (m.group(1).replace("\\", "/"), m.group(2).replace("\\", "/"), [])
            sections.append(current)
            continue
        m = DOCTESTS.match(line)
        if m:
            current = ("doc", m.group(1), [])
            sections.append(current)
            continue
        m = TEST.match(line)
        if m and current:
            name = re.sub(r" - (should panic|compile fail|compile)$", "", m.group(1))
            if current[0] == "doc":
                name = name.replace("\\", "/")
            current[2].append(name)
    return sections, platform


def compare(workspace, sections, platform):
    """Differences between the log and the source, as lines."""
    workspace.load(platform)
    rows = collect(workspace, [platform])
    static = collections.defaultdict(collections.Counter)
    for crate, source, name in rows:
        static[crate, source][name] += 1
    owners = {}
    for target in workspace.targets:
        owners.setdefault(target.name.replace("-", "_"), target.crate)

    logged = collections.defaultdict(collections.Counter)
    out = []
    for source, binary, names in sections:
        if source == "doc":
            key = (binary.replace("_", "-"), "doc")
        else:
            crates = [t.crate for t in workspace.targets if t.source == source]
            m = re.search(r"/build/([\w-]+)/[0-9a-f]+/", binary)
            stem = re.sub(r"-[0-9a-f]+(\.exe)?\)?$", "", binary.rsplit("/", 1)[-1])
            if m and m.group(1) in crates:
                crate = m.group(1)
            elif len(crates) == 1:
                crate = crates[0]
            elif source.startswith("src/") and owners.get(stem) in crates:
                crate = owners[stem]
            elif crates:
                crate = max(crates, key=lambda c: sum((static[c, source] & collections.Counter(names)).values()))
            else:
                crate = "?"
            key = (crate, source)
        logged[key].update(names)
    for key in sorted(set(static) | set(logged)):
        for name in sorted((logged[key] - static[key]).elements()):
            out.append("only in log:    %s %s %s" % (key[0], key[1], name))
        for name in sorted((static[key] - logged[key]).elements()):
            out.append("only in source: %s %s %s" % (key[0], key[1], name))
    return out, sum(sum(c.values()) for c in logged.values()), len(rows)


def main(argv=None):
    parser = argparse.ArgumentParser(description="Test levels of the Rust workspace.")
    default = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    parser.add_argument("--root", default=default, help="repository root")
    parser.add_argument("--csv", metavar="FILE", help="write one line per test")
    parser.add_argument("--check", metavar="LOG", help="compare the names with a cargo test log")
    parser.add_argument("--platform", choices=PLATFORMS, help="platform of the log")
    args = parser.parse_args(argv)
    gc.disable()  # millions of small objects, none of them garbage before the end
    if not os.path.isdir(os.path.join(args.root, "crates")):
        parser.error("no crates/ folder in " + args.root)
    if args.check and not os.path.isfile(args.check):
        parser.error("no such log: " + args.check)
    workspace = Workspace(args.root)
    if args.csv or not args.check:
        rows = collect(workspace, PLATFORMS)
        if args.csv:
            write_csv(rows, args.csv)
        print_table(rows, PLATFORMS, sys.stdout)
    if not args.check:
        return 0
    sections, platform = read_log(args.check)
    platform = args.platform or platform
    if not sections or not platform:
        print("check: no test programs in the log", file=sys.stdout)
        return 1
    differences, logged, static = compare(workspace, sections, platform)
    for line in differences:
        print(line)
    print(
        "check (%s): %d names in log, %d in source, %d differences"
        % (platform, logged, static, len(differences))
    )
    return 1 if differences else 0


if __name__ == "__main__":
    sys.setrecursionlimit(5000)
    sys.exit(main())
