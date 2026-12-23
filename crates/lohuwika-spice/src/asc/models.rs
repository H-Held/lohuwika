// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Models that the sheet and the files it includes define (LoHuWiKa#266).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::read;
use crate::lexer::{logical_lines, path_argument, Line};

/// An included file that is still to be read.
struct File {
    path: PathBuf,
    /// Path as the directive gives it, with `/`.
    shown: String,
    /// Section of `.lib <file> <section>` in lower case; empty: the whole file.
    section: String,
    /// Included inside of a subcircuit: its models are not known outside.
    local: bool,
}

#[derive(Default)]
pub(super) struct Models {
    /// Names in lower case.
    pub(super) names: HashSet<String>,
    /// One text for each file that cannot be read.
    pub(super) unreadable: Vec<String>,
    files: Vec<File>,
}

/// Models of `directives` and of the files they include, relative to `folder`.
pub(super) fn known(directives: &[String], folder: &Path) -> Models {
    let mut m = Models::default();
    let lines = logical_lines(&directives.join("\n"), "", false, None);
    m.scan(&lines, folder, "", false);
    // Files can include each other: each one is read once per way of use.
    let mut seen = HashSet::new();
    while let Some(f) = m.files.pop() {
        let same = std::fs::canonicalize(&f.path).unwrap_or_else(|_| f.path.clone());
        if !seen.insert((same, f.section.clone(), f.local)) {
            continue;
        }
        match read::text(&f.path) {
            Ok(text) => {
                let folder = f.path.parent().unwrap_or(Path::new(""));
                let lines = logical_lines(&text, "", false, None);
                m.scan(&lines, folder, &f.section, f.local);
            }
            Err(e) => {
                let place = format!("{}: ", f.path.display());
                let reason = e.message.strip_prefix(&place).unwrap_or(&e.message);
                let text = format!("included file {}: {reason}", f.shown);
                if !m.unreadable.contains(&text) {
                    m.unreadable.push(text);
                }
            }
        }
    }
    m
}

impl Models {
    fn include(&mut self, file: &str, section: &str, folder: &Path, local: bool) {
        let shown = file.replace('\\', "/");
        self.files.push(File {
            path: folder.join(&shown),
            shown,
            section: section.to_ascii_lowercase(),
            local,
        });
    }

    fn scan(&mut self, lines: &[Line], folder: &Path, section: &str, local: bool) {
        let mut inside = section.is_empty();
        // Open sections that nobody asked for, open subcircuits.
        let (mut skipped, mut subcircuits) = (0_usize, 0_usize);
        for l in lines {
            let mut words = l.text.split_whitespace();
            let command = words.next().unwrap_or_default();
            let active = inside && skipped == 0;
            let local = local || subcircuits > 0;
            match command {
                ".lib" => {
                    let (name, wanted) = path_argument(&l.orig);
                    // One word: a file for LTspice, else the start of a section.
                    let file = folder.join(name.replace('\\', "/"));
                    if !wanted.is_empty() || file.is_file() {
                        if active {
                            self.include(&name, &wanted, folder, local);
                        }
                    } else if !inside && skipped == 0 && name.eq_ignore_ascii_case(section) {
                        inside = true;
                    } else {
                        skipped += 1;
                    }
                }
                ".endl" if skipped > 0 => skipped -= 1,
                ".endl" if inside && !section.is_empty() => return,
                _ if !active => {}
                ".include" | ".inc" => {
                    self.include(&path_argument(&l.orig).0, "", folder, local);
                }
                ".subckt" => subcircuits += 1,
                ".ends" => subcircuits = subcircuits.saturating_sub(1),
                ".model" if !local => {
                    self.names.extend(words.next().map(str::to_owned));
                }
                ".end" => return,
                _ => {}
            }
        }
    }
}
