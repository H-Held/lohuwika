// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Library manifests (SPEC section 2), dependencies, and merging of
//! libraries (SPEC section 3).

mod glob;
mod manifest;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::diag::{Diagnostics, Loc};
use crate::part::{check_part_set, PartInfo};
use crate::util::{join_quoted, suggestion_hint};

pub use glob::{glob_files, has_wildcards};

/// A dependency declared in `[[dependencies]]`.
#[derive(Debug, Clone, Default)]
pub struct Dependency {
    pub name: String,
    pub path: String,
    /// Location of `path`.
    pub loc: Loc,
    pub len: usize,
    /// Index of the loaded dependency in the [`LibrarySet`].
    pub lib: usize,
}

/// An override declared in `[[overrides]]`.
#[derive(Debug, Clone, Default)]
pub struct Override {
    pub id: String,
    pub library: String,
    pub reason: String,
    /// Location of `id`.
    pub loc: Loc,
    pub len: usize,
    pub lib_loc: Loc,
    pub lib_len: usize,
}

/// A loaded library manifest with its part files.
#[derive(Debug, Clone, Default)]
pub struct Library {
    pub manifest_path: String,
    pub manifest_display: String,
    /// Directory of the manifest.
    pub dir: String,
    pub name: String,
    pub version: String,
    pub license: String,
    /// The TOML parsed and `[library]` present.
    pub manifest_ok: bool,
    pub deps: Vec<Dependency>,
    pub overrides: Vec<Override>,
    pub parts: Vec<PartInfo>,
}

/// How a part id defined by two libraries is resolved by `merge`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictPolicy {
    Error,
    First,
    Last,
}

/// The part chosen for an id: library index and part index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergedPart {
    pub lib: usize,
    pub part: usize,
}

/// One decision of a merge, for the report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergeRecord {
    pub id: String,
    pub kept_library: String,
    pub dropped_library: String,
    /// "override: <reason>", "identical", "on-conflict=first" or "on-conflict=last".
    pub reason: String,
}

/// The data files that are not the same for two parts with the same text, line ends aside
/// (LoHuWiKa#315). A file that only one of the parts has, or that cannot be read, is not the same.
fn other_data(a: &PartInfo, b: &PartInfo) -> Vec<String> {
    let read = |p: &PartInfo, file: &String| {
        if !p.data_files.contains(file) {
            return None;
        }
        let folder = Path::new(&p.path).parent().unwrap_or(Path::new(""));
        std::fs::read(folder.join(file)).ok()
    };
    let same = |file: &String| match (read(a, file), read(b, file)) {
        (Some(a), Some(b)) => a == b || lines(&a).eq(lines(&b)),
        _ => false,
    };
    let files: BTreeSet<&String> = a.data_files.iter().chain(&b.data_files).collect();
    files.into_iter().filter(|f| !same(f)).cloned().collect()
}

/// The bytes with `\r\n` and `\r` as `\n`.
fn lines(bytes: &[u8]) -> impl Iterator<Item = u8> + '_ {
    let mut last = 0;
    bytes.iter().filter_map(move |&c| {
        let end_of_crlf = c == b'\n' && last == b'\r';
        last = c;
        (!end_of_crlf).then_some(if c == b'\r' { b'\n' } else { c })
    })
}

/// All libraries loaded in one run.
#[derive(Debug, Default)]
pub struct LibrarySet {
    /// Loaded libraries in load order.
    pub libs: Vec<Library>,
    by_key: BTreeMap<String, usize>,
    files: usize,
}

impl LibrarySet {
    /// Creates an empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads a manifest and, recursively, its dependencies; checks all part
    /// files. Returns the index of the library (its fields tell whether the
    /// manifest could be read).
    pub fn load(&mut self, diags: &mut Diagnostics, manifest_path: &str, display: &str) -> usize {
        let mut stack = Vec::new();
        self.load_impl(diags, manifest_path, display, &mut stack)
    }

    /// Number of files read (manifests and part files).
    pub fn files_read(&self) -> usize {
        self.files
    }

    /// Dependencies first, in listed order; each library once.
    pub fn order(&self, roots: &[usize]) -> Vec<usize> {
        fn visit(set: &LibrarySet, l: usize, seen: &mut BTreeSet<usize>, out: &mut Vec<usize>) {
            if !seen.insert(l) {
                return;
            }
            for d in &set.libs[l].deps {
                visit(set, d.lib, seen, out);
            }
            out.push(l);
        }
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        for &r in roots {
            visit(self, r, &mut seen, &mut out);
        }
        out
    }

    /// Merges the libraries in the given order (SPEC section 3). Returns the
    /// chosen part per id, sorted by id.
    pub fn merge(
        &self,
        diags: &mut Diagnostics,
        ordered: &[usize],
        policy: ConflictPolicy,
        records: &mut Vec<MergeRecord>,
    ) -> BTreeMap<String, MergedPart> {
        self.check_overrides_target(diags, ordered);
        let mut merged: BTreeMap<String, MergedPart> = BTreeMap::new();
        for &li in ordered {
            let lib = &self.libs[li];
            let mut seen_here: BTreeSet<&str> = BTreeSet::new();
            for (pi, p) in lib.parts.iter().enumerate() {
                if !p.loaded || p.id.is_empty() || !seen_here.insert(p.id.as_str()) {
                    continue;
                }
                let Some(prev) = merged.get(&p.id).copied() else {
                    merged.insert(p.id.clone(), MergedPart { lib: li, part: pi });
                    continue;
                };
                let prev_lib = &self.libs[prev.lib];
                let prev_part = &prev_lib.parts[prev.part];
                let ov = lib
                    .overrides
                    .iter()
                    .find(|o| o.id == p.id && o.library == prev_lib.name);
                if let Some(ov) = ov {
                    records.push(MergeRecord {
                        id: p.id.clone(),
                        kept_library: lib.name.clone(),
                        dropped_library: prev_lib.name.clone(),
                        reason: format!("override: {}", ov.reason),
                    });
                    merged.insert(p.id.clone(), MergedPart { lib: li, part: pi });
                    continue;
                }
                let same_text = prev_part.content == p.content;
                let other_data = if same_text {
                    other_data(prev_part, p)
                } else {
                    Vec::new()
                };
                if same_text && other_data.is_empty() {
                    let msg = format!(
                        "part `{}` is identical in libraries `{}` and `{}`; it is used once",
                        p.id, prev_lib.name, lib.name
                    );
                    diags.report(
                        "W0124",
                        p.id_loc.clone(),
                        msg,
                        "remove one copy, or add an [[overrides]] entry to state which library owns it",
                        p.id_len,
                    );
                    records.push(MergeRecord {
                        id: p.id.clone(),
                        kept_library: prev_lib.name.clone(),
                        dropped_library: lib.name.clone(),
                        reason: "identical".to_string(),
                    });
                    continue;
                }
                match policy {
                    ConflictPolicy::Error => {
                        let mut msg = format!(
                            "part `{}` is defined by library `{}` (version {}, {}) and by library `{}` (version {})",
                            p.id, prev_lib.name, prev_part.version, prev_part.display, lib.name, p.version
                        );
                        if !other_data.is_empty() {
                            msg += &format!(
                                "; their data files {} differ",
                                join_quoted(&other_data, 0)
                            );
                        }
                        let hint = format!(
                            "add [[overrides]] id = \"{}\", library = \"{}\" to the manifest of `{}`, or rename one of the parts",
                            p.id, prev_lib.name, lib.name
                        );
                        diags.report("E0123", p.id_loc.clone(), msg, hint, p.id_len);
                    }
                    ConflictPolicy::First => {
                        records.push(MergeRecord {
                            id: p.id.clone(),
                            kept_library: prev_lib.name.clone(),
                            dropped_library: lib.name.clone(),
                            reason: "on-conflict=first".to_string(),
                        });
                    }
                    ConflictPolicy::Last => {
                        records.push(MergeRecord {
                            id: p.id.clone(),
                            kept_library: lib.name.clone(),
                            dropped_library: prev_lib.name.clone(),
                            reason: "on-conflict=last".to_string(),
                        });
                        merged.insert(p.id.clone(), MergedPart { lib: li, part: pi });
                    }
                }
            }
        }
        merged
    }

    /// Overrides must name an earlier library that defines the id (E0125).
    fn check_overrides_target(&self, diags: &mut Diagnostics, ordered: &[usize]) {
        for (i, &li) in ordered.iter().enumerate() {
            let lib = &self.libs[li];
            for ov in &lib.overrides {
                let target = ordered[..i]
                    .iter()
                    .rev()
                    .map(|&j| &self.libs[j])
                    .find(|l| l.name == ov.library);
                let Some(target) = target else {
                    let names: Vec<String> = ordered[..i]
                        .iter()
                        .map(|&j| self.libs[j].name.clone())
                        .collect();
                    let hint = if names.is_empty() {
                        "add the library to [[dependencies]] first".to_string()
                    } else {
                        suggestion_hint(&ov.library, &names, "libraries", 12)
                    };
                    let msg = format!(
                        "override of `{}` names library `{}`, which is not a dependency of `{}`",
                        ov.id, ov.library, lib.name
                    );
                    diags.report("E0125", ov.lib_loc.clone(), msg, hint, ov.lib_len);
                    continue;
                };
                let found = target.parts.iter().any(|p| p.id == ov.id);
                if !found {
                    let ids: Vec<String> = target.parts.iter().map(|p| p.id.clone()).collect();
                    let msg = format!(
                        "library `{}` has no part `{}` to override",
                        ov.library, ov.id
                    );
                    let hint = suggestion_hint(&ov.id, &ids, "parts", 6);
                    diags.report("E0125", ov.loc.clone(), msg, hint, ov.len);
                }
            }
        }
    }

    /// Runs the part-set checks on all parts of one library (duplicate ids).
    pub(crate) fn check_library_duplicates(&self, diags: &mut Diagnostics, idx: usize) {
        let ptrs: Vec<&PartInfo> = self.libs[idx].parts.iter().collect();
        check_part_set(&ptrs, diags, true, false);
    }
}

#[cfg(test)]
mod tests;
