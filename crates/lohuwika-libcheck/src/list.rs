// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The `list` command (LoHuWiKa#038 R6): the parts of libraries, for programs that offer them.

use std::collections::BTreeMap;
use std::path::Path;

use lohuwika_libformat::diag::{render_report_text, Diagnostics, Loc};
use lohuwika_libformat::library::LibrarySet;
use lohuwika_libformat::part::{check_part_file, PartInfo};
use lohuwika_libformat::toml::{self, Node};
use lohuwika_libformat::util::{display_path, fmt_g, json_escape};

use crate::check::path_join_display;
use crate::cli::{err, out, parse_options, usage_error, EXIT_ERRORS, EXIT_OK};

/// `list [--format=text|json] <path>...`: a manifest, a folder with one, or a part file.
pub fn cmd_list(args: &[String]) -> i32 {
    let o = match parse_options(args, false) {
        Ok(o) => o,
        Err(e) => return usage_error(&e),
    };
    if o.paths.is_empty() {
        return usage_error("list needs at least one path");
    }
    let mut diags = Diagnostics::new();
    let mut libs = LibrarySet::new();
    let mut loose = Vec::new();
    for arg in &o.paths {
        let (path, shown) = (Path::new(arg), display_path(arg));
        let manifest = path.join("library.toml");
        if manifest.is_file() {
            let shown = path_join_display(&shown, "library.toml");
            libs.load(&mut diags, &manifest.to_string_lossy(), &shown);
        } else if path.file_name().is_some_and(|n| n == "library.toml") {
            libs.load(&mut diags, arg, &shown);
        } else if path.is_file() {
            loose.push(check_part_file(arg, &shown, &mut diags));
        } else {
            let hint = "give a library.toml, its folder or a part file";
            let text = "no part library here";
            diags.report("E0002", Loc::new(shown, 0, 0), text, hint, 1);
        }
    }
    let parts = libs.libs.iter().flat_map(|l| &l.parts).chain(&loose);
    let parts = parts.filter(|p| p.loaded && !p.id.is_empty());
    // Sorted by id; of two parts with the same id the first.
    let mut rows: BTreeMap<&str, &PartInfo> = BTreeMap::new();
    for p in parts {
        rows.entry(&p.id).or_insert(p);
    }
    let texts: Vec<String> = rows
        .values()
        .map(|p| if o.format == "json" { json(p) } else { line(p) })
        .collect();
    if o.format == "json" {
        out(&format!("[\n{}\n]\n", texts.join(",\n")));
    } else {
        out(&texts.concat());
    }
    diags.finalize();
    if diags.errors() > 0 {
        err(&render_report_text(&diags, libs.files_read() + loose.len()));
        return EXIT_ERRORS;
    }
    EXIT_OK
}

/// Category and name of a part.
fn labels(p: &PartInfo) -> [String; 2] {
    let root = toml::parse(&p.content).ok();
    let part = root.as_ref().and_then(|r| r.get("part")?.as_table());
    ["category", "name"].map(|key| {
        let value = part.and_then(|t| t.get(key)).and_then(Node::as_str);
        value.unwrap_or_default().to_owned()
    })
}

fn line(p: &PartInfo) -> String {
    let [category, name] = labels(p);
    format!("{}\t{category}\t{name}\n", p.id)
}

fn json(p: &PartInfo) -> String {
    let [category, name] = labels(p);
    let mut text = format!(
        "  {{\"id\": \"{}\", \"category\": \"{}\", \"name\": \"{}\", \"file\": \"{}\"",
        json_escape(&p.id),
        json_escape(&category),
        json_escape(&name),
        json_escape(&p.display)
    );
    if let Some(fuse) = &p.fuse {
        let list: Vec<String> = fuse.ratings.iter().map(|e| fmt_g(e.rating_a)).collect();
        text.push_str(&format!(", \"rating_a\": [{}]", list.join(", ")));
    }
    text.push('}');
    text
}
