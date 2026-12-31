// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The `merge` command: combines libraries into one output directory.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use lohuwika_libformat::diag::{Diagnostics, Loc};
use lohuwika_libformat::library::{ConflictPolicy, LibrarySet, MergeRecord};
use lohuwika_libformat::part::{check_part_set, PartInfo};
use lohuwika_libformat::paths::{canonical_key, join_display, lexically_normal, parent_display};
use lohuwika_libformat::util::{display_path, json_escape};

use crate::check::{finish, path_join_display};
use crate::cli::{err, parse_options, usage_error, EXIT_OUTPUT};

/// Escapes a string for a TOML basic string (quotes and backslashes only).
fn toml_escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if c == '"' || c == '\\' {
            o.push('\\');
        }
        o.push(c);
    }
    o
}

/// `path` relative to `base`, with forward slashes; `None` when it is not below `base`.
fn relative_to(path: &str, base: &str) -> Option<String> {
    let p = lexically_normal(&path.replace('\\', "/"));
    let b = lexically_normal(&base.replace('\\', "/"));
    if b == "." {
        let drive = p.as_bytes().get(1) == Some(&b':');
        let outside = p == ".." || p.starts_with("../") || p.starts_with('/') || drive;
        return (!outside).then_some(p);
    }
    let rest = p.strip_prefix(b.trim_end_matches('/'))?;
    // `b` can be `..`, and `p` lead further up.
    let rest = rest.strip_prefix('/')?;
    (rest != ".." && !rest.starts_with("../")).then(|| rest.to_string())
}

/// A file of the merged library, collected before anything is written.
struct OutFile {
    /// Path below the output directory, normalised, with forward slashes.
    rel: String,
    bytes: Vec<u8>,
}

/// The places of the merged parts, below the output directory.
struct Places {
    /// Directory per library.
    subdir: BTreeMap<usize, String>,
    /// Name of the directory for parts that cannot keep their place, per library.
    external: BTreeMap<usize, String>,
    /// Lower-case place to place: on Windows, names that differ only in case are one file.
    taken: BTreeMap<String, String>,
}

impl Places {
    fn new(libs: &LibrarySet, ordered: &[usize]) -> Self {
        let mut subdir = BTreeMap::new();
        let mut external = BTreeMap::new();
        let mut used: BTreeSet<String> = BTreeSet::new();
        for &l in ordered {
            let lib = &libs.libs[l];
            let base = if lib.name.is_empty() {
                "library"
            } else {
                &lib.name
            };
            let name = free_name(base, &used);
            used.insert(name.clone());
            subdir.insert(l, name);
            let mut inside: BTreeSet<String> = BTreeSet::new();
            for part in &lib.parts {
                let Some(rel) = relative_to(&part.path, &lib.dir) else {
                    continue;
                };
                for place in std::iter::once(rel.clone())
                    .chain(part.data_files.iter().map(|d| beside(&rel, d)))
                {
                    let first = place.split('/').next().unwrap_or_default();
                    inside.insert(first.to_lowercase());
                }
            }
            external.insert(l, free_name("external", &inside));
        }
        Places {
            subdir,
            external,
            taken: BTreeMap::new(),
        }
    }

    /// The place of a part file. It keeps its path in the library, except when that leads out of the
    /// library directory or would put two files in one place: then the part gets a directory of its own.
    fn of_part(&mut self, l: usize, dir: &str, part: &PartInfo) -> String {
        let sub = self.subdir.get(&l).map_or("library", String::as_str);
        let free = |p: &str| self.taken.get(&p.to_lowercase()).map_or(true, |t| t == p);
        let own = relative_to(&part.path, dir)
            .map(|rel| format!("{sub}/{rel}"))
            .filter(|p| free(p) && part.data_files.iter().all(|d| free(&beside(p, d))));
        let place = own.unwrap_or_else(|| {
            let external = self.external.get(&l).map_or("external", String::as_str);
            let path = part.path.replace('\\', "/");
            let file = path.rsplit('/').next().unwrap_or_default();
            format!("{sub}/{external}/{}/{file}", part.id)
        });
        for p in
            std::iter::once(place.clone()).chain(part.data_files.iter().map(|d| beside(&place, d)))
        {
            self.taken.insert(p.to_lowercase(), p);
        }
        place
    }
}

/// `base`, or `base-2`, `base-3`, ... when it is in `used`.
fn free_name(base: &str, used: &BTreeSet<String>) -> String {
    let mut name = base.to_string();
    let mut i = 2;
    while used.contains(&name) {
        name = format!("{base}-{i}");
        i += 1;
    }
    name
}

/// The place of the data file `data` of the part file at `place`.
fn beside(place: &str, data: &str) -> String {
    join_display(&parent_display(place), data)
}

/// Name of the library per file that the merge read, also of the parts that it dropped. The keys are
/// those of [`canonical_key`].
fn source_files(libs: &LibrarySet) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for lib in &libs.libs {
        let mut add = |path: &str| found.insert(canonical_key(path), lib.name.clone());
        add(&lib.manifest_path);
        for part in &lib.parts {
            add(&part.path);
            let folder = Path::new(&part.path).parent().unwrap_or(Path::new(""));
            for data in &part.data_files {
                add(&folder.join(data).to_string_lossy());
            }
        }
    }
    found
}

/// Writes the files below `out`. Nothing is written when a file is in the way (without `force`),
/// when a file of `sources` would be replaced, or when a link could lead out of `out`. The error is
/// the text for the user.
fn write_files(
    out_arg: &str,
    files: &[OutFile],
    force: bool,
    sources: &BTreeMap<String, String>,
) -> Result<(), String> {
    let out = Path::new(out_arg);
    let shown = |rel: &str| path_join_display(out_arg, rel);
    let cannot = |rel: &str| format!("cannot write `{}`", shown(rel));
    let mut old: Vec<&str> = Vec::new();
    for f in files {
        // Every folder on the way, then the file itself.
        let ends = f.rel.match_indices('/').map(|(i, _)| i);
        for end in ends.chain(std::iter::once(f.rel.len())) {
            let rel = &f.rel[..end];
            let meta = match std::fs::symlink_metadata(out.join(rel)) {
                Ok(m) => m,
                Err(e) if e.kind() == ErrorKind::NotFound => break,
                // For example a file where a folder must be.
                Err(_) => return Err(cannot(&f.rel)),
            };
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "`{}` is a link; merge writes only inside of the output directory",
                    shown(rel)
                ));
            }
            if end < f.rel.len() {
                if !meta.is_dir() {
                    return Err(format!("`{}` is not a directory", shown(rel)));
                }
            } else if meta.is_dir() {
                return Err(format!("`{}` is a directory", shown(rel)));
            } else if let Some(name) = sources.get(&canonical_key(&out.join(rel).to_string_lossy()))
            {
                return Err(format!(
                    "`{}` is a file of the source library `{name}`; choose another output directory",
                    shown(rel)
                ));
            } else if force {
                old.push(rel);
            } else {
                return Err(format!(
                    "`{}` already exists; use --force to overwrite",
                    shown(rel)
                ));
            }
        }
    }
    // Removed, not written over: a hard link to a file elsewhere must not change that file.
    for rel in old {
        match std::fs::remove_file(out.join(rel)) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(cannot(rel)),
            _ => {}
        }
    }
    for f in files {
        write_new(&out.join(&f.rel), &f.bytes).map_err(|_| cannot(&f.rel))?;
    }
    Ok(())
}

/// Writes a file that does not exist yet, with its parent directories. A file with the same bytes is
/// fine: on Windows, a part may name one data file in two spellings.
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::File::create_new(path) {
        Ok(mut f) => f.write_all(bytes),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => match std::fs::read(path) {
            Ok(b) if b == bytes => Ok(()),
            _ => Err(e),
        },
        Err(e) => Err(e),
    }
}

/// The `merge` command.
pub fn cmd_merge(args: &[String]) -> i32 {
    let o = match parse_options(args, true) {
        Ok(o) => o,
        Err(e) => return usage_error(&e),
    };
    if o.out.is_empty() {
        return usage_error("merge needs an output directory: -o <dir>");
    }
    if o.paths.len() < 2 {
        return usage_error("merge needs at least two library manifests");
    }
    let mut diags = Diagnostics::new();
    let mut libs = LibrarySet::new();
    let mut roots: Vec<usize> = Vec::new();
    for a in &o.paths {
        let mut p = PathBuf::from(a);
        let mut disp = display_path(a);
        if p.is_dir() {
            p.push("library.toml");
            disp = path_join_display(&disp, "library.toml");
        }
        if !p.is_file() {
            diags.report(
                "E0002",
                Loc::new(disp, 0, 0),
                "library manifest not found",
                "pass the path of a library.toml or its directory",
                1,
            );
            continue;
        }
        roots.push(libs.load(&mut diags, &p.to_string_lossy(), &disp));
    }
    let ordered = libs.order(&roots);
    let policy = match o.on_conflict.as_str() {
        "first" => ConflictPolicy::First,
        "last" => ConflictPolicy::Last,
        _ => ConflictPolicy::Error,
    };
    let mut records: Vec<MergeRecord> = Vec::new();
    let merged = libs.merge(&mut diags, &ordered, policy, &mut records);
    let ptrs: Vec<&PartInfo> = merged
        .values()
        .map(|mp| &libs.libs[mp.lib].parts[mp.part])
        .collect();
    check_part_set(&ptrs, &mut diags, false, true);
    diags.finalize();
    if diags.errors() > 0 || (o.deny_warnings && diags.warnings() > 0) {
        let rc = finish(&mut diags, libs.files_read(), &o);
        err("merge: nothing written because of the errors above\n");
        return rc;
    }

    // Everything is read before the first file is written.
    let mut files: Vec<OutFile> = Vec::new();
    let mut places = Places::new(&libs, &ordered);
    let mut part_paths: Vec<String> = Vec::new();
    let mut report_parts = String::new();
    for (id, mp) in &merged {
        let lib = &libs.libs[mp.lib];
        let part = &lib.parts[mp.part];
        let src = PathBuf::from(&part.path);
        let rel_out = places.of_part(mp.lib, &lib.dir, part);
        let mut sources = vec![(rel_out.clone(), src.clone())];
        for df in &part.data_files {
            let dsrc = src.parent().unwrap_or(Path::new("")).join(df);
            sources.push((beside(&rel_out, df), dsrc));
        }
        for (rel, from) in sources {
            if files.iter().any(|f| f.rel == rel) {
                continue; // a data file of two parts
            }
            let Ok(bytes) = std::fs::read(&from) else {
                err(&format!(
                    "lohuwika-libcheck: cannot read `{}`\n",
                    display_path(&from.to_string_lossy())
                ));
                return EXIT_OUTPUT;
            };
            files.push(OutFile { rel, bytes });
        }
        part_paths.push(rel_out.clone());
        if !report_parts.is_empty() {
            report_parts.push_str(",\n");
        }
        report_parts.push_str(&format!(
            "    {{\"id\": \"{}\", \"library\": \"{}\", \"file\": \"{}\"}}",
            json_escape(id),
            json_escape(&lib.name),
            json_escape(&rel_out)
        ));
    }
    part_paths.sort();

    let mut sources = String::new();
    let mut report_libs = String::new();
    let mut license = ordered.first().map_or_else(
        || "CC-BY-4.0".to_string(),
        |&l| libs.libs[l].license.clone(),
    );
    for &l in &ordered {
        let lib = &libs.libs[l];
        if !sources.is_empty() {
            sources.push_str(", ");
        }
        sources.push_str(&format!("{} {}", lib.name, lib.version));
        if !report_libs.is_empty() {
            report_libs.push_str(",\n");
        }
        report_libs.push_str(&format!(
            "    {{\"name\": \"{}\", \"version\": \"{}\", \"manifest\": \"{}\", \"license\": \"{}\"}}",
            json_escape(&lib.name),
            json_escape(&lib.version),
            json_escape(&lib.manifest_display),
            json_escape(&lib.license)
        ));
        if lib.license != license {
            license = "CC-BY-4.0".to_string();
        }
    }

    let mut manifest = format!(
        "# SPDX-License-Identifier: {license}\n# Generated by lohuwika-libcheck merge.\n\
         format_version = \"0.1\"\n\n[library]\nname = \"merged\"\nversion = \"0.0.0\"\n\
         description = \"Merged from: {}\"\nlicense = \"{license}\"\nparts = [\n",
        toml_escape(&sources)
    );
    for pp in &part_paths {
        manifest.push_str(&format!("  \"{}\",\n", toml_escape(pp)));
    }
    manifest.push_str("]\n");

    let mut recs = String::new();
    for r in &records {
        if !recs.is_empty() {
            recs.push_str(",\n");
        }
        recs.push_str(&format!(
            "    {{\"id\": \"{}\", \"kept\": \"{}\", \"dropped\": \"{}\", \"reason\": \"{}\"}}",
            json_escape(&r.id),
            json_escape(&r.kept_library),
            json_escape(&r.dropped_library),
            json_escape(&r.reason)
        ));
    }
    let report = format!(
        "{{\n  \"schema\": \"lohuwika-merge-report/1\",\n  \"libraries\": [\n{report_libs}\n  ],\n  \"parts\": [\n{report_parts}\n  ],\n  \"replaced\": [\n{recs}\n  ]\n}}\n"
    );
    let manifests = [("library.toml", manifest), ("MERGE_REPORT.json", report)];
    let manifests = manifests.map(|(rel, text)| OutFile {
        rel: rel.to_string(),
        bytes: text.into_bytes(),
    });
    files.splice(0..0, manifests);
    if let Err(e) = write_files(&o.out, &files, o.force, &source_files(&libs)) {
        err(&format!("lohuwika-libcheck: {e}\n"));
        return EXIT_OUTPUT;
    }
    let rc = finish(&mut diags, libs.files_read(), &o);
    err(&format!(
        "merge: wrote {} parts to {}\n",
        merged.len(),
        display_path(&o.out)
    ));
    for r in &records {
        err(&format!(
            "  {}: kept {}, dropped {} ({})\n",
            r.id, r.kept_library, r.dropped_library, r.reason
        ));
    }
    rc
}

#[cfg(test)]
mod tests {
    use super::{beside, free_name, relative_to, toml_escape, write_new, BTreeSet};

    #[test]
    fn quotes_and_backslashes_are_escaped_for_toml() {
        assert_eq!(toml_escape(r#"a"b\c"#), r#"a\"b\\c"#);
        assert_eq!(toml_escape("plain 'x'"), "plain 'x'");
    }

    #[test]
    fn a_taken_name_gets_the_next_free_number() {
        let used: BTreeSet<String> = ["a", "a-2"].map(String::from).into();
        assert_eq!(free_name("a", &used), "a-3");
        assert_eq!(free_name("b", &used), "b");
    }

    #[test]
    fn a_data_file_lies_next_to_its_part() {
        assert_eq!(beside("lib/parts/x.toml", "d.csv"), "lib/parts/d.csv");
        assert_eq!(beside("x.toml", "d.csv"), "d.csv");
    }

    #[test]
    fn an_existing_file_is_accepted_only_with_the_same_bytes() {
        let dir =
            std::env::temp_dir().join(format!("lohuwika-libcheck-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("sub").join("f");
        assert!(write_new(&file, b"one").is_ok());
        assert!(write_new(&file, b"one").is_ok());
        let e = write_new(&file, b"two").map_err(|e| e.kind());
        assert_eq!(e, Err(std::io::ErrorKind::AlreadyExists));
        assert_eq!(std::fs::read(&file).ok().as_deref(), Some(&b"one"[..]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// LoHuWiKa#293: a path that is not below the library directory is no relative path.
    #[test]
    fn relative_paths_stay_below_the_base() {
        for (path, base, want) in [
            ("p2/parts/x.toml", "p2", Some("parts/x.toml")),
            ("../p2/x.toml", "../p2", Some("x.toml")),
            ("./x.toml", ".", Some("x.toml")),
            ("../x.toml", "..", Some("x.toml")),
            ("p2\\parts\\x.toml", "p2", Some("parts/x.toml")),
            ("p2/../common/x.toml", "p2", None),
            ("p22/x.toml", "p2", None),
            ("./../x.toml", ".", None),
            ("../../x.toml", "..", None),
            ("/abs/x.toml", ".", None),
            ("C:/abs/x.toml", ".", None),
            ("D:\\x.toml", "C:\\lib", None),
        ] {
            assert_eq!(relative_to(path, base).as_deref(), want, "{path} {base}");
        }
    }
}
