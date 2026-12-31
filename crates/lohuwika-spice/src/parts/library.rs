// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Loaded part libraries: files, merge, validation result per part.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use lohuwika_libformat::diag::{self, Diagnostics, Severity};
use lohuwika_libformat::library::{ConflictPolicy, LibrarySet};
use lohuwika_libformat::part::def::PartDef;
use lohuwika_libformat::part::{check_part_set, PartInfo};
use lohuwika_libformat::paths::{fs_join, join_display, parent_display};
use lohuwika_libformat::util::display_path;

use crate::netlist::SourceLoc;

/// Error in a part, a library or the card of a part instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartError {
    /// Code, for example `E0200`.
    pub code: String,
    /// File, empty without a position.
    pub file: String,
    /// 1-based line, 0 for the whole file.
    pub line: usize,
    /// 1-based column.
    pub col: usize,
    /// One-line message.
    pub message: String,
}

impl PartError {
    pub(crate) fn new(code: &str, place: &Place, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            file: place.file.clone(),
            line: place.line,
            col: place.col,
            message: message.into(),
        }
    }

    /// Validator message as error. Codes of the format check stay; an element type or a
    /// node that does not exist is the engine's E0205.
    fn from_diagnostic(d: &diag::Diagnostic) -> Self {
        let mut code = d.code.as_str();
        let mut message = d.message.clone();
        let element_type = ["`type` of element ", "`element` "]
            .iter()
            .any(|start| d.message.starts_with(start));
        if code == "E0007" && element_type {
            let found = d.message.rsplit('`').nth(1).unwrap_or_default();
            message = format!("unknown model element type '{found}'");
            code = "E0205";
        } else if code == "E0040" {
            code = "E0205";
        }
        Self {
            code: code.to_owned(),
            file: d.loc.file.clone(),
            line: d.loc.line,
            col: d.loc.col,
            message,
        }
    }

    /// `file:line:col: ` or less when the position is not known.
    fn position(&self) -> String {
        match (self.file.is_empty(), self.line) {
            (true, _) => String::new(),
            (false, 0) => format!("{}: ", self.file),
            _ => format!("{}:{}:{}: ", self.file, self.line, self.col),
        }
    }
}

impl fmt::Display for PartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}error[{}]: {}",
            self.position(),
            self.code,
            self.message
        )
    }
}

impl std::error::Error for PartError {}

/// Position in a netlist or part file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Place {
    pub file: String,
    pub line: usize,
    pub col: usize,
}

impl Place {
    /// As the position of a netlist line.
    pub fn loc(&self) -> SourceLoc {
        SourceLoc {
            file: self.file.clone(),
            line: self.line,
            col: self.col,
        }
    }
}

/// One part file of the merged libraries.
#[derive(Debug, Clone)]
pub struct PartFile {
    /// Part id; the path when the file has none.
    pub id: String,
    /// Path shown in messages.
    pub display: String,
    /// Errors of the validator.
    pub errors: Vec<PartError>,
    /// The part, `None` when it has errors.
    pub def: Option<PartDef>,
}

/// Part libraries merged by SPEC section 3 (LoHuWiKa#010). Files are only read.
#[derive(Debug, Clone, Default)]
pub struct PartLibrary {
    files: Vec<PartFile>,
    by_id: BTreeMap<String, usize>,
    /// Folder per library and the same for messages, the libraries of the caller last.
    folders: Vec<(String, String)>,
}

impl PartLibrary {
    /// Load the library directories `dirs` (each with a `library.toml`) and their
    /// dependencies. Errors in one part file do not fail the load: see [`PartFile::errors`].
    ///
    /// ```
    /// use lohuwika_spice::parts::PartLibrary;
    /// let e = PartLibrary::load(&["no/such/dir"]).unwrap_err();
    /// assert_eq!(e[0].to_string(), "error[E0207]: no/such/dir: no library.toml");
    /// ```
    ///
    /// # Errors
    /// No `library.toml` in a directory, errors in a manifest, or parts that conflict.
    pub fn load<S: AsRef<str>>(dirs: &[S]) -> Result<Self, Vec<PartError>> {
        let nowhere = Place::default();
        let mut diags = Diagnostics::new();
        let mut libs = LibrarySet::new();
        let mut roots = Vec::new();
        let mut errors = Vec::new();
        for dir in dirs {
            let dir = dir.as_ref();
            let manifest = Path::new(dir).join("library.toml");
            if !manifest.is_file() {
                let text = format!("{dir}: no library.toml");
                errors.push(PartError::new("E0207", &nowhere, text));
                continue;
            }
            let shown = display_path(&format!(
                "{}/library.toml",
                dir.trim_end_matches(['/', '\\'])
            ));
            roots.push(libs.load(&mut diags, &manifest.to_string_lossy(), &shown));
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let ordered = libs.order(&roots);
        let merged = libs.merge(&mut diags, &ordered, ConflictPolicy::Error, &mut Vec::new());
        let mut infos: Vec<&PartInfo> = merged
            .values()
            .map(|m| &libs.libs[m.lib].parts[m.part])
            .collect();
        // Files without a readable id are part of the library too: never drop them silently.
        for &l in &ordered {
            let lost = |p: &&PartInfo| !p.loaded || p.id.is_empty();
            infos.extend(libs.libs[l].parts.iter().filter(lost));
        }
        check_part_set(&infos, &mut diags, false, true);
        diags.finalize();

        let mut found: BTreeMap<String, Vec<PartError>> = BTreeMap::new();
        for d in diags.items() {
            if d.severity == Severity::Error {
                let e = PartError::from_diagnostic(d);
                found.entry(d.loc.file.clone()).or_default().push(e);
            }
        }
        let mut lib = Self {
            folders: ordered
                .iter()
                .map(|&l| &libs.libs[l])
                .map(|l| (l.dir.clone(), parent_display(&l.manifest_display)))
                .collect(),
            ..Self::default()
        };
        let mut data_used = BTreeSet::new();
        for info in infos {
            let mut errors = found.remove(&info.display).unwrap_or_default();
            let folder = info.display.rfind('/').map_or("", |k| &info.display[..=k]);
            for data in &info.data_files {
                // Data files can be shared: the errors stay for the next part.
                let file = display_path(&format!("{folder}{data}"));
                if let Some(e) = found.get(&file) {
                    errors.extend(e.iter().cloned());
                    data_used.insert(file);
                }
            }
            let def = if errors.is_empty() {
                PartDef::from_info(info)
            } else {
                None
            };
            if def.is_none() && errors.is_empty() {
                let place = Place {
                    file: info.display.clone(),
                    ..Place::default()
                };
                errors.push(PartError::new("E0207", &place, "the part cannot be read"));
            }
            if !info.id.is_empty() {
                lib.by_id.insert(info.id.clone(), lib.files.len());
            }
            lib.files.push(PartFile {
                id: if info.id.is_empty() {
                    info.display.clone()
                } else {
                    info.id.clone()
                },
                display: info.display.clone(),
                errors,
                def,
            });
        }
        // What is left belongs to no kept part: manifests, conflicts, duplicate ids.
        let left: Vec<PartError> = found
            .into_iter()
            .filter(|(file, _)| !data_used.contains(file))
            .flat_map(|(_, e)| e)
            .collect();
        if left.is_empty() {
            Ok(lib)
        } else {
            Err(left)
        }
    }

    /// All part files, parts sorted by id.
    #[must_use]
    pub fn files(&self) -> &[PartFile] {
        &self.files
    }

    /// Errors of all part files.
    pub fn errors(&self) -> impl Iterator<Item = &PartError> {
        self.files.iter().flat_map(|f| &f.errors)
    }

    /// Path of the profile `name` (LoHuWiKa#012) and the same for messages: `profiles/<name>.csv`
    /// of the library that has it, else of the last library.
    ///
    /// # Errors
    /// Text of the problem when several libraries have the profile.
    pub(crate) fn profile(&self, name: &str) -> Result<(PathBuf, String), String> {
        let file = format!("profiles/{name}.csv");
        let paths: Vec<_> = self
            .folders
            .iter()
            .map(|(dir, shown)| (fs_join(dir, &file), join_display(shown, &file)))
            .collect();
        let mut found: Vec<_> = paths.iter().filter(|(p, _)| p.is_file()).collect();
        if found.len() > 1 {
            let list: Vec<&str> = found.iter().map(|(_, s)| s.as_str()).collect();
            return Err(format!(
                "profile: '{name}' is in several libraries: {}",
                list.join(", ")
            ));
        }
        let nowhere = || (PathBuf::from(&file), file.clone());
        Ok(found
            .pop()
            .or(paths.last())
            .cloned()
            .unwrap_or_else(nowhere))
    }

    /// Part file by id.
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&PartFile> {
        self.by_id.get(id).map(|&k| &self.files[k])
    }
}

#[cfg(test)]
mod tests {
    use lohuwika_libformat::diag::{Diagnostic, Loc};

    use super::*;

    fn error(file: &str, line: usize) -> String {
        let place = Place {
            file: file.to_owned(),
            line,
            col: 4,
        };
        PartError::new("E0201", &place, "m").to_string()
    }

    fn converted(code: &str, message: &str) -> (String, String) {
        let e = PartError::from_diagnostic(&Diagnostic {
            code: code.to_owned(),
            severity: Severity::Error,
            message: message.to_owned(),
            loc: Loc::new("f", 2, 3),
            len: 0,
            hint: String::new(),
        });
        (e.code, e.message)
    }

    #[test]
    fn a_message_gives_as_much_position_as_is_known() {
        assert_eq!(error("", 3), "error[E0201]: m");
        assert_eq!(error("a.toml", 0), "a.toml: error[E0201]: m");
        assert_eq!(error("a.toml", 3), "a.toml:3:4: error[E0201]: m");
    }

    #[test]
    fn an_unknown_element_type_or_node_becomes_e0205() {
        for start in ["`type` of element ", "`element` "] {
            let got = converted("E0007", &format!("{start}is `Q9`"));
            let want = "unknown model element type 'Q9'".to_owned();
            assert_eq!(got, ("E0205".to_owned(), want), "{start}");
        }
        assert_eq!(converted("E0040", "no node").0, "E0205");
    }

    #[test]
    fn other_validator_errors_keep_code_and_text() {
        let text = "`name` is `Q9`";
        assert_eq!(
            converted("E0007", text),
            ("E0007".to_owned(), text.to_owned())
        );
    }

    #[test]
    fn a_profile_that_no_library_has_is_looked_for_in_the_last_one() {
        let folder = |d: &str| (d.to_owned(), d.to_owned());
        let library = PartLibrary {
            folders: vec![folder("no-a"), folder("no-b")],
            ..PartLibrary::default()
        };
        let (_, shown) = library.profile("day").expect("no conflict");
        assert_eq!(shown, "no-b/profiles/day.csv");
        let (path, shown) = PartLibrary::default().profile("day").expect("no library");
        assert_eq!(shown, "profiles/day.csv");
        assert_eq!(path, PathBuf::from("profiles/day.csv"));
    }
}
