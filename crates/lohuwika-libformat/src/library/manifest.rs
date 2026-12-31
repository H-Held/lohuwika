// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Loading of one `library.toml` and of its dependencies.

use std::path::Path;

use crate::ctx::{opt, req, Ctx, Misplaced, VT};
use crate::diag::{Diagnostics, Loc};
use crate::part::spec::FORMAT_VERSIONS;
use crate::part::{check_part_file, PartInfo};
use crate::paths::{canonical_key, fs_join, join_display, parent_dir, parent_display};
use crate::toml::{self, Node, Table};
use crate::util::{is_library_name, parse_semver, parse_version_req, version_satisfies};

use super::glob::{glob_files, has_wildcards};
use super::{Dependency, Library, LibrarySet, Override};

const ACCEPTED_LIBRARY_LICENSES: &[&str] = &["CC-BY-4.0", "CC0-1.0"];

impl LibrarySet {
    pub(super) fn load_impl(
        &mut self,
        diags: &mut Diagnostics,
        manifest_path: &str,
        display: &str,
        stack: &mut Vec<String>,
    ) -> usize {
        let key = canonical_key(manifest_path);
        if let Some(&idx) = self.by_key.get(&key) {
            return idx;
        }
        let idx = self.libs.len();
        let dir = parent_dir(manifest_path);
        self.libs.push(Library {
            manifest_path: manifest_path.to_string(),
            manifest_display: display.to_string(),
            dir,
            ..Library::default()
        });
        self.by_key.insert(key, idx);
        let dir_display = parent_display(display);

        let bytes = std::fs::read(Path::new(manifest_path)).ok();
        self.files += 1;
        let Some(bytes) = bytes else {
            let mut ctx = Ctx::new(diags, display);
            ctx.report1(
                "E0002",
                Loc::new(display, 0, 0),
                "cannot read library manifest",
                "check that the path exists and is readable",
            );
            return idx;
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        diags.add_source(display, &text);
        let root = match toml::parse_bytes(&bytes) {
            Ok(r) => r,
            Err(e) => {
                let mut ctx = Ctx::new(diags, display);
                let loc = ctx.at_pos(e.pos);
                ctx.report1(
                    "E0001",
                    loc,
                    e.message,
                    "see https://toml.io/en/v1.0.0 for the syntax; strings need double quotes",
                );
                return idx;
            }
        };
        let mut ctx = Ctx::new(diags, display);
        self.check_format_version(&mut ctx, &root);
        let part_hint =
            "this looks like a part file; only library manifests may be named `library.toml`";
        ctx.keys(
            &root,
            "the library manifest",
            &[
                opt("format_version", VT::Any),
                req("library", VT::Table),
                opt("dependencies", VT::ArrayOfTables),
                opt("overrides", VT::ArrayOfTables),
            ],
            &[
                Misplaced::new("part", part_hint),
                Misplaced::new("pins", part_hint),
                Misplaced::new("model", part_hint),
                Misplaced::new("parts", "`parts` belongs inside [library]"),
                Misplaced::new("name", "`name` belongs inside [library]"),
                Misplaced::new("version", "`version` belongs inside [library]"),
            ],
        );
        let Some(lt) = root.get("library").and_then(Node::as_table) else {
            return idx;
        };
        self.libs[idx].manifest_ok = true;
        ctx.keys(
            lt,
            "[library]",
            &[
                req("name", VT::String),
                req("version", VT::String),
                req("description", VT::String),
                req("license", VT::String),
                opt("authors", VT::ArrayOfStrings),
                req("parts", VT::ArrayOfStrings),
                opt("exclude", VT::ArrayOfStrings),
            ],
            &[
                Misplaced::new(
                    "dependencies",
                    "write dependencies as top-level [[dependencies]] tables",
                ),
                Misplaced::new(
                    "overrides",
                    "write overrides as top-level [[overrides]] tables",
                ),
            ],
        );
        self.read_library_fields(&mut ctx, idx, lt);

        let files = self.collect_part_files(&mut ctx, idx, lt);
        for f in files {
            let full = fs_join(&self.libs[idx].dir, &f)
                .to_string_lossy()
                .into_owned();
            let pdisplay = join_display(&dir_display, &f);
            let mut pi: PartInfo = check_part_file(&full, &pdisplay, ctx.diags);
            self.files += 1;
            pi.library = self.libs[idx].name.clone();
            self.libs[idx].parts.push(pi);
        }

        self.load_dependencies(&mut ctx, idx, &root, &dir_display, stack);
        self.load_overrides(&mut ctx, idx, &root);

        self.check_library_duplicates(ctx.diags, idx);
        idx
    }

    fn check_format_version(&self, ctx: &mut Ctx, root: &Table) {
        match root.get("format_version") {
            Some(fv) => {
                let s = fv.as_str();
                if !s.is_some_and(|s| FORMAT_VERSIONS.contains(&s)) {
                    let what = match s {
                        Some(s) => format!("`{s}`"),
                        None => fv.type_name().to_string(),
                    };
                    let loc = ctx.at(fv);
                    let len = ctx.value_len(fv);
                    ctx.report(
                        "E0003",
                        loc,
                        format!("unsupported format_version {what}"),
                        "this validator reads format_version = \"0.1\" and \"0.2\"",
                        len,
                    );
                }
            }
            None => ctx.report1(
                "E0003",
                Loc::new(ctx.file.clone(), 1, 1),
                "missing `format_version`",
                "add `format_version = \"0.2\"` at the top of the file",
            ),
        }
    }

    /// `name`, `version` and `license` of `[library]`.
    fn read_library_fields(&mut self, ctx: &mut Ctx, idx: usize, lt: &Table) {
        if let Some(n) = lt.get("name").filter(|n| n.is_string()) {
            let name = n.as_str().unwrap_or_default().to_string();
            if !is_library_name(&name) {
                let loc = ctx.at(n);
                let len = ctx.value_len(n);
                ctx.report(
                    "E0012",
                    loc,
                    format!("library name `{name}` is not valid"),
                    "use lower-case letters, digits, `_` and `-`, starting with a letter",
                    len,
                );
            }
            self.libs[idx].name = name;
        }
        if let Some(n) = lt.get("version").filter(|n| n.is_string()) {
            let version = n.as_str().unwrap_or_default().to_string();
            if parse_semver(&version).is_none() {
                let loc = ctx.at(n);
                let len = ctx.value_len(n);
                ctx.report(
                    "E0014",
                    loc,
                    format!("invalid version `{version}`"),
                    "use a semantic version MAJOR.MINOR.PATCH, e.g. \"0.1.0\"",
                    len,
                );
            }
            self.libs[idx].version = version;
        }
        if let Some(n) = lt.get("license").filter(|n| n.is_string()) {
            let license = n.as_str().unwrap_or_default().to_string();
            if !ACCEPTED_LIBRARY_LICENSES.contains(&license.as_str()) {
                let loc = ctx.at(n);
                let len = ctx.value_len(n);
                ctx.report(
                    "E0021",
                    loc,
                    format!("licence `{license}` is not accepted for a part library"),
                    "use `CC-BY-4.0` or `CC0-1.0`",
                    len,
                );
            }
            self.libs[idx].license = license;
        }
    }

    /// The part files listed in `parts` (globs expanded, `exclude` honoured),
    /// relative to the manifest directory, without duplicates.
    fn collect_part_files(&self, ctx: &mut Ctx, idx: usize, lt: &Table) -> Vec<String> {
        let dir = self.libs[idx].dir.clone();
        let mut excluded: Vec<String> = Vec::new();
        for pat in ctx.strings(lt, "exclude") {
            excluded.extend(glob_files(&dir, &pat));
        }
        let mut files: Vec<String> = Vec::new();
        if let Some(pa) = lt.get("parts").and_then(Node::as_array) {
            for e in pa {
                let Some(s) = e.as_str() else { continue };
                let pat = s.to_string();
                if !has_wildcards(&pat) {
                    if !fs_join(&dir, &pat).is_file() {
                        let loc = ctx.at(e);
                        let len = ctx.value_len(e);
                        ctx.report(
                            "E0002",
                            loc,
                            format!("file `{pat}` listed in `parts` does not exist"),
                            "paths are relative to the directory of library.toml",
                            len,
                        );
                        continue;
                    }
                    files.push(crate::paths::lexically_normal(&pat));
                    continue;
                }
                let kept: Vec<String> = glob_files(&dir, &pat)
                    .into_iter()
                    .filter(|m| m.ends_with(".toml") && m != "library.toml")
                    .collect();
                if kept.is_empty() {
                    let loc = ctx.at(e);
                    let len = ctx.value_len(e);
                    ctx.report(
                        "W0120",
                        loc,
                        format!("pattern `{pat}` matches no part file"),
                        "check the pattern; `*` does not cross `/`, use `**` for subdirectories",
                        len,
                    );
                }
                files.extend(kept);
            }
        }
        let mut unique: Vec<String> = Vec::new();
        for f in files {
            if !unique.contains(&f) && !excluded.contains(&f) {
                unique.push(f);
            }
        }
        unique
    }

    fn load_dependencies(
        &mut self,
        ctx: &mut Ctx,
        idx: usize,
        root: &Table,
        dir_display: &str,
        stack: &mut Vec<String>,
    ) {
        let key = canonical_key(&self.libs[idx].manifest_path);
        stack.push(key);
        let Some(da) = root
            .get("dependencies")
            .filter(|n| crate::ctx::matches(n, VT::ArrayOfTables))
        else {
            stack.pop();
            return;
        };
        for (di, dn) in da.as_array().unwrap_or_default().iter().enumerate() {
            let Some(d) = dn.as_table() else { continue };
            let where_ = format!("[[dependencies]] entry {}", di + 1);
            ctx.keys(
                d,
                &where_,
                &[
                    req("name", VT::String),
                    req("path", VT::String),
                    opt("version", VT::String),
                ],
                &[],
            );
            let (Some(name), Some(path)) = (ctx.str(d, "name"), ctx.str(d, "path")) else {
                continue;
            };
            let Some(path_node) = d.get("path") else {
                continue;
            };
            let mut dep = Dependency {
                name: name.clone(),
                path: path.clone(),
                loc: ctx.at(path_node),
                len: ctx.value_len(path_node),
                lib: 0,
            };
            let lib_dir = self.libs[idx].dir.clone();
            let mut target = fs_join(&lib_dir, &path);
            let mut target_display = join_display(dir_display, &path);
            if target.is_dir() {
                target.push("library.toml");
                target_display = join_display(&target_display, "library.toml");
            }
            if !target.is_file() {
                let msg = format!("dependency `{name}`: no library manifest at `{target_display}`");
                let hint = "`path` is relative to this library.toml and names a directory or its library.toml";
                ctx.report("E0121", dep.loc.clone(), msg, hint, dep.len);
                continue;
            }
            let target_str = target.to_string_lossy().into_owned();
            let tkey = canonical_key(&target_str);
            if stack.contains(&tkey) {
                let lib_name = self.libs[idx].name.clone();
                let msg = format!("dependency cycle: `{name}` depends back on `{lib_name}`");
                let hint = "libraries must not depend on each other in a circle; move shared parts into a third library";
                ctx.report("E0126", dep.loc.clone(), msg, hint, dep.len);
                continue;
            }
            let dl = self.load_impl(ctx.diags, &target_str, &target_display, stack);
            dep.lib = dl;
            let (dl_ok, dl_name, dl_version) = {
                let l = &self.libs[dl];
                (l.manifest_ok, l.name.clone(), l.version.clone())
            };
            if dl_ok && !dl_name.is_empty() && dl_name != name {
                if let Some(nn) = d.get("name") {
                    let loc = ctx.at(nn);
                    let len = ctx.value_len(nn);
                    let msg = format!("dependency `{name}` points to library `{dl_name}`");
                    ctx.report(
                        "E0121",
                        loc,
                        msg,
                        format!("set name = \"{dl_name}\" or fix `path`"),
                        len,
                    );
                }
            }
            if let Some(vn) = d.get("version").filter(|v| v.is_string()) {
                let req_text = vn.as_str().unwrap_or_default().to_string();
                if dl_ok {
                    match parse_version_req(&req_text) {
                        None => {
                            let loc = ctx.at(vn);
                            let len = ctx.value_len(vn);
                            let msg = format!("invalid version requirement `{req_text}`");
                            let hint = "e.g. \">=0.1.0, <0.2.0\", \"^1.2.0\" or \"=1.0.0\"";
                            ctx.report("E0014", loc, msg, hint, len);
                        }
                        Some(reqs) => {
                            if let Some(v) = parse_semver(&dl_version) {
                                if !version_satisfies(&v, &reqs) {
                                    let loc = ctx.at(vn);
                                    let len = ctx.value_len(vn);
                                    let msg = format!(
                                        "dependency `{name}` requires version `{req_text}`, found {dl_version}"
                                    );
                                    ctx.report(
                                        "E0122",
                                        loc,
                                        msg,
                                        "update the dependency or change the requirement",
                                        len,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            self.libs[idx].deps.push(dep);
        }
        stack.pop();
    }

    fn load_overrides(&mut self, ctx: &mut Ctx, idx: usize, root: &Table) {
        let Some(oa) = root
            .get("overrides")
            .filter(|n| crate::ctx::matches(n, VT::ArrayOfTables))
        else {
            return;
        };
        for (oi, on) in oa.as_array().unwrap_or_default().iter().enumerate() {
            let Some(o) = on.as_table() else { continue };
            let where_ = format!("[[overrides]] entry {}", oi + 1);
            ctx.keys(
                o,
                &where_,
                &[
                    req("id", VT::String),
                    req("library", VT::String),
                    req("reason", VT::String),
                ],
                &[],
            );
            let (Some(id), Some(library)) = (ctx.str(o, "id"), ctx.str(o, "library")) else {
                continue;
            };
            let (Some(id_node), Some(lib_node)) = (o.get("id"), o.get("library")) else {
                continue;
            };
            let ov = Override {
                id,
                library,
                reason: ctx.str(o, "reason").unwrap_or_default(),
                loc: ctx.at(id_node),
                len: ctx.value_len(id_node),
                lib_loc: ctx.at(lib_node),
                lib_len: ctx.value_len(lib_node),
            };
            self.libs[idx].overrides.push(ov);
        }
    }
}

#[cfg(test)]
mod tests;
