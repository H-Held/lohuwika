// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The `check` command: part files, directories and library manifests.

use std::path::{Path, PathBuf, MAIN_SEPARATOR, MAIN_SEPARATOR_STR};

use lohuwika_libformat::comm;
use lohuwika_libformat::diag::{render_report_json, render_report_text, Diagnostics, Loc};
use lohuwika_libformat::library::{ConflictPolicy, LibrarySet};
use lohuwika_libformat::part::{check_part_file, check_part_set, PartInfo};
use lohuwika_libformat::paths::{canonical_key, lexically_normal};
use lohuwika_libformat::util::display_path;

use crate::cli::{out, parse_options, usage_error, Options, EXIT_ERRORS, EXIT_OK};
use crate::points::cmd_points;

/// Joins a display directory and a relative path with `/`.
pub fn path_join_display(base: &str, rel: &str) -> String {
    let joined = if base.is_empty() {
        rel.to_string()
    } else if base.ends_with('/') || base.ends_with('\\') {
        format!("{base}{rel}")
    } else {
        format!("{base}/{rel}")
    };
    display_path(&joined)
}

/// Prints the report and computes the exit code.
pub fn finish(diags: &mut Diagnostics, files: usize, o: &Options) -> i32 {
    diags.finalize();
    if o.format == "json" {
        out(&render_report_json(diags, files));
    } else {
        out(&render_report_text(diags, files));
    }
    if diags.errors() > 0 {
        return EXIT_ERRORS;
    }
    if o.deny_warnings && diags.warnings() > 0 {
        return EXIT_ERRORS;
    }
    EXIT_OK
}

/// Checks a set of loose part files as one group.
fn check_loose(
    files: &[(String, String)],
    diags: &mut Diagnostics,
    count: &mut usize,
    store: &mut Vec<PartInfo>,
) {
    let first = store.len();
    for (path, display) in files {
        let info = check_part_file(path, display, diags);
        store.push(info);
        *count += 1;
    }
    let ptrs: Vec<&PartInfo> = store[first..].iter().collect();
    check_part_set(&ptrs, diags, true, true);
}

/// Checks all libraries of the roots: merged parts plus parts without a
/// valid id (their references are still checked).
fn check_libraries(libs: &LibrarySet, roots: &[usize], diags: &mut Diagnostics) {
    for &root in roots {
        let ordered = libs.order(&[root]);
        let mut records = Vec::new();
        let merged = libs.merge(diags, &ordered, ConflictPolicy::Error, &mut records);
        let mut ptrs: Vec<&PartInfo> = merged
            .values()
            .map(|mp| &libs.libs[mp.lib].parts[mp.part])
            .collect();
        for &l in &ordered {
            for p in &libs.libs[l].parts {
                if !p.loaded || p.id.is_empty() {
                    ptrs.push(p);
                }
            }
        }
        check_part_set(&ptrs, diags, false, true);
    }
}

/// Lists the `.toml` files below a directory: (native path, relative path).
fn walk_toml(base: &str, rel: &str, out_files: &mut Vec<(String, String)>) {
    let dir = if rel.is_empty() {
        PathBuf::from(base)
    } else {
        Path::new(base).join(rel)
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            walk_toml(base, &child_rel, out_files);
        } else if entry.path().is_file() && name.ends_with(".toml") {
            // The reference tool builds the paths with the native separator.
            let sep = if base.ends_with(['/', '\\']) {
                String::new()
            } else {
                MAIN_SEPARATOR.to_string()
            };
            let native_rel = child_rel.replace('/', MAIN_SEPARATOR_STR);
            out_files.push((format!("{base}{sep}{native_rel}"), child_rel));
        }
    }
}

/// The `check` command.
pub fn cmd_check(args: &[String]) -> i32 {
    // LoHuWiKa#038 R7.
    let mut args = args.to_vec();
    let points = args.iter().position(|a| a == "--datasheet-points");
    let points = match points {
        None => None,
        Some(k) if k + 1 < args.len() => args.drain(k..k + 2).nth(1),
        Some(_) => return usage_error("--datasheet-points needs a CSV file"),
    };
    let o = match parse_options(&args, false) {
        Ok(o) => o,
        Err(e) => return usage_error(&e),
    };
    if let Some(csv) = points {
        return cmd_points(&csv, &o);
    }
    if o.paths.is_empty() {
        return usage_error("check needs at least one path");
    }
    let mut diags = Diagnostics::new();
    let mut libs = LibrarySet::new();
    let mut roots: Vec<usize> = Vec::new();
    let mut store: Vec<PartInfo> = Vec::new();
    let mut loose_count = 0usize;

    for arg in &o.paths {
        let p = Path::new(arg);
        let disp = display_path(arg);
        if p.is_dir() {
            let manifest = p.join("library.toml");
            if manifest.is_file() {
                let mdisp = path_join_display(&disp, "library.toml");
                roots.push(libs.load(&mut diags, &manifest.to_string_lossy(), &mdisp));
                continue;
            }
            let mut all: Vec<(String, String)> = Vec::new();
            walk_toml(arg, "", &mut all);
            all.sort();
            let mut local_roots: Vec<usize> = Vec::new();
            for (f, rel) in &all {
                if is_manifest(f) {
                    let mdisp = path_join_display(&disp, rel);
                    local_roots.push(libs.load(&mut diags, f, &mdisp));
                }
            }
            // A directory with a library.toml belongs to that library: files
            // below it are checked only if the manifest lists them.
            let library_dirs: Vec<String> = all
                .iter()
                .filter(|(f, _)| is_manifest(f))
                .map(|(f, _)| format!("{}/", canonical_key(&parent_string(f))))
                .collect();
            let mut loose: Vec<(String, String)> = Vec::new();
            for (f, rel) in &all {
                if is_manifest(f) {
                    continue;
                }
                let cf = canonical_key(f);
                if library_dirs.iter().any(|dir| cf.starts_with(dir.as_str())) {
                    continue;
                }
                let rel = lexically_normal(&rel.replace('\\', "/"));
                loose.push((f.clone(), path_join_display(&disp, &rel)));
            }
            roots.extend(local_roots);
            check_loose(&loose, &mut diags, &mut loose_count, &mut store);
        } else if p.is_file() {
            if is_manifest(arg) {
                roots.push(libs.load(&mut diags, arg, &disp));
            } else if check_tolerances(arg, &disp, &mut diags) {
                loose_count += 1;
            } else {
                check_loose(
                    &[(arg.clone(), disp.clone())],
                    &mut diags,
                    &mut loose_count,
                    &mut store,
                );
            }
        } else {
            diags.report(
                "E0002",
                Loc::new(disp, 0, 0),
                "path does not exist",
                "check the spelling of the path",
                1,
            );
        }
    }
    check_libraries(&libs, &roots, &mut diags);
    finish(&mut diags, loose_count + libs.files_read(), &o)
}

/// Check `path` as a table of timing tolerances (LoHuWiKa#041) if it is one.
fn check_tolerances(path: &str, display: &str, diags: &mut Diagnostics) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(doc) = lohuwika_libformat::toml::parse(&text) else {
        return false;
    };
    if !doc.contains(comm::FORMAT_KEY) {
        return false;
    }
    diags.add_source(display, &text);
    comm::read(&doc, display, diags);
    true
}

/// True if the path names a `library.toml` file.
fn is_manifest(path: &str) -> bool {
    Path::new(path)
        .file_name()
        .is_some_and(|n| n == "library.toml")
}

/// Parent directory of a native path string ("." when there is none).
fn parent_string(path: &str) -> String {
    match Path::new(path).parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_string_lossy().into_owned(),
        _ => ".".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_displayed_path_gets_one_separator() {
        for (base, want) in [
            ("", "x.toml"),
            ("lib", "lib/x.toml"),
            ("lib/", "lib/x.toml"),
            ("lib\\", "lib/x.toml"),
            ("./lib", "lib/x.toml"),
        ] {
            assert_eq!(path_join_display(base, "x.toml"), want, "{base}");
        }
    }

    #[test]
    fn only_the_file_name_library_toml_is_a_manifest() {
        assert!(is_manifest("a/library.toml"));
        for other in ["a/mylibrary.toml", "library.toml.bak", "a/library", ""] {
            assert!(!is_manifest(other), "{other}");
        }
    }

    #[test]
    fn a_file_without_a_folder_has_the_parent_dot() {
        assert_eq!(parent_string("a/b.toml"), "a");
        assert_eq!(parent_string("b.toml"), ".");
    }
}
