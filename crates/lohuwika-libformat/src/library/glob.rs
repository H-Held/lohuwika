// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Glob patterns of the `parts` and `exclude` keys (SPEC section 2): `*` and
//! `?` match within one path segment, `**` matches any number of segments.

use std::path::Path;

/// True if the pattern contains a wildcard.
pub fn has_wildcards(pattern: &str) -> bool {
    pattern.contains(['*', '?'])
}

/// Wildcard match of one segment with backtracking for `*`.
fn match_segment(p: &[u8], s: &[u8]) -> bool {
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while si < s.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi] == s[si]) {
            pi += 1;
            si += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some(pi);
            pi += 1;
            mark = si;
        } else if let Some(st) = star {
            pi = st + 1;
            mark += 1;
            si = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

fn match_path(ps: &[&str], i: usize, ss: &[&str], j: usize) -> bool {
    if i == ps.len() {
        return j == ss.len();
    }
    if ps[i] == "**" {
        return (j..=ss.len()).any(|k| match_path(ps, i + 1, ss, k));
    }
    if j == ss.len() {
        return false;
    }
    match_segment(ps[i].as_bytes(), ss[j].as_bytes()) && match_path(ps, i + 1, ss, j + 1)
}

/// True if a file below the folder `ss` can match the pattern `ps`. It may say
/// true too often (that only costs time), but never false too often: `**` can
/// match any depth, and a file needs at least one segment more than its folder.
fn can_match_below(ps: &[&str], ss: &[&str]) -> bool {
    for (i, p) in ps.iter().enumerate() {
        if *p == "**" {
            return true;
        }
        match ss.get(i) {
            None => return true,
            Some(s) if !match_segment(p.as_bytes(), s.as_bytes()) => return false,
            Some(_) => {}
        }
    }
    false
}

/// Collects the relative paths (forward slashes) of the regular files below
/// `base` that match `ps`, without following directory links. Folders that
/// cannot contain a match are not read.
fn collect(base: &Path, rel: &str, ps: &[&str], out: &mut Vec<String>) {
    let dir = if rel.is_empty() {
        base.to_path_buf()
    } else {
        base.join(rel)
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = if rel.is_empty() {
            name
        } else {
            format!("{rel}/{name}")
        };
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        let ss: Vec<&str> = child.split('/').collect();
        if is_dir {
            if can_match_below(ps, &ss) {
                collect(base, &child, ps, out);
            }
        // The name test comes first: `is_file` asks the file system.
        } else if match_path(ps, 0, &ss, 0) && entry.path().is_file() {
            out.push(child);
        }
    }
}

/// Expands a glob pattern relative to `dir`. Returns relative paths with `/`,
/// sorted.
pub fn glob_files(dir: &str, pattern: &str) -> Vec<String> {
    let ps: Vec<&str> = pattern.split('/').collect();
    let mut out = Vec::new();
    collect(
        Path::new(if dir.is_empty() { "." } else { dir }),
        "",
        &ps,
        &mut out,
    );
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_matching() {
        assert!(match_segment(b"*.toml", b"a.toml"));
        assert!(!match_segment(b"*.toml", b"a.csv"));
        assert!(match_segment(b"a?c", b"abc"));
        assert!(match_path(&["**", "*.toml"], 0, &["x", "y", "z.toml"], 0));
        assert!(match_path(&["extra", "*.toml"], 0, &["extra", "a.toml"], 0));
        assert!(!match_path(
            &["extra", "*.toml"],
            0,
            &["extra", "sub", "a.toml"],
            0
        ));
    }

    /// The simple way: all files of the whole tree, then the filter.
    fn reference(dir: &str, pattern: &str) -> Vec<String> {
        fn walk(base: &Path, rel: &str, out: &mut Vec<String>) {
            let Ok(entries) = std::fs::read_dir(base.join(rel)) else {
                return;
            };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let child = if rel.is_empty() {
                    name
                } else {
                    format!("{rel}/{name}")
                };
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    walk(base, &child, out);
                } else if entry.path().is_file() {
                    out.push(child);
                }
            }
        }
        let mut all = Vec::new();
        walk(
            Path::new(if dir.is_empty() { "." } else { dir }),
            "",
            &mut all,
        );
        let ps: Vec<&str> = pattern.split('/').collect();
        all.retain(|rel| match_path(&ps, 0, &rel.split('/').collect::<Vec<_>>(), 0));
        all.sort();
        all
    }

    /// Temporary folder, removed on drop.
    struct Tree(std::path::PathBuf);

    impl Tree {
        fn new(name: &str, files: &[&str]) -> Tree {
            let root =
                std::env::temp_dir().join(format!("lohuwika-glob-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).expect("temporary folder");
            for file in files {
                let path = root.join(file);
                std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
                std::fs::write(path, "").expect("file");
            }
            Tree(root)
        }

        fn dir(&self) -> String {
            self.0.to_string_lossy().into_owned()
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn glob_files_equals_the_filtered_full_tree() {
        let tree = Tree::new(
            "tree",
            &[
                "a.toml",
                "b.csv",
                "Upper.TOML",
                "x",
                "parts/x.toml",
                "parts/notes.md",
                "parts/loads/l.toml",
                "parts/loads/deep/d.toml",
                "parts/loads/deep/x.toml",
                "parts/noise/n.toml",
                "sub/parts/loads/z.toml",
                ".hidden/h.toml",
                "dir.v2/q.toml",
                "folder.toml/inner.toml",
            ],
        );
        std::fs::create_dir_all(tree.0.join("empty/inner")).expect("folder");
        let dir = tree.dir();
        let patterns = [
            "",
            "*",
            "?",
            "**",
            "**/*",
            "**/**",
            "**/*.toml",
            "**/x.toml",
            "**/**/x.toml",
            "**/loads/*.toml",
            "**/loads/**",
            "*.toml",
            "a.toml",
            "x",
            "parts",
            "parts/",
            "parts/*",
            "parts/*.toml",
            "parts/**",
            "parts/**/**",
            "parts/**/*.toml",
            "parts/**/d.toml",
            "parts/*/*.toml",
            "parts/loads/l.toml",
            "parts/loads",
            "parts/?oads/*.toml",
            "p*/l*/*.toml",
            "*/*.toml",
            "*/*/*/*/*/*",
            "??????/*.toml",
            "folder.toml",
            "folder.toml/*",
            "*.toml/*.toml",
            "dir.v2/*.toml",
            "dir.*/*",
            ".hidden/*",
            ".*/*",
            "PARTS/*.toml",
            "Parts/**",
            "parts/*.TOML",
            "upper.toml",
            "Upper.*",
            "/parts/*.toml",
            "parts//x.toml",
            "empty/*",
            "empty/**",
            "missing/*.toml",
            "missing/**",
            "parts/*.nothing",
        ];
        for pattern in patterns {
            assert_eq!(
                glob_files(&dir, pattern),
                reference(&dir, pattern),
                "pattern `{pattern}`"
            );
        }
        assert_eq!(
            glob_files(&dir, "parts/**/*.toml"),
            [
                "parts/loads/deep/d.toml",
                "parts/loads/deep/x.toml",
                "parts/loads/l.toml",
                "parts/noise/n.toml",
                "parts/x.toml",
            ]
        );
        assert_eq!(
            glob_files(&dir, "**/loads/*.toml"),
            ["parts/loads/l.toml", "sub/parts/loads/z.toml"]
        );
        assert_eq!(glob_files(&dir, "*.toml"), ["a.toml"]);
        assert!(glob_files(&dir, "PARTS/*.toml").is_empty());
        assert!(glob_files(&format!("{dir}/missing"), "**").is_empty());
    }

    #[test]
    fn glob_files_without_a_folder_searches_the_current_one() {
        for pattern in ["*.toml", "src/**/*.rs", "src/*/glob.rs", "no/**"] {
            assert_eq!(
                glob_files("", pattern),
                reference("", pattern),
                "pattern `{pattern}`"
            );
        }
        assert_eq!(glob_files("", "src/*/glob.rs"), ["src/library/glob.rs"]);
    }

    #[test]
    fn patterns_of_the_shipped_library_give_the_same_files() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
        let text = std::fs::read_to_string(format!("{dir}/library.toml")).expect("manifest");
        let manifest = toml_edit::ImDocument::parse(text).expect("TOML");
        let patterns = manifest["library"]["parts"]
            .as_array()
            .expect("`parts` array");
        assert!(!patterns.is_empty());
        for pattern in patterns {
            let pattern = pattern.as_str().expect("string");
            let files = glob_files(dir, pattern);
            assert!(!files.is_empty(), "pattern `{pattern}`");
            assert_eq!(files, reference(dir, pattern), "pattern `{pattern}`");
        }
    }
}
