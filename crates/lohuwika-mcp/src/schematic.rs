// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The saved schematic of a project: its sheets, and a copy for `kicad-cli`, which writes a
//! `.kicad_prl` next to a file with a project (LoHuWiKa#023, LoHuWiKa#377).

use crate::checks::{self, CheckConfig};
use crate::error::McpError;
use crate::kicad_cli::svg_args;
use lohuwika_sexpr::{self as sexpr, Sx};
use std::ffi::OsStr;
use std::path::{Component as Part, Path, PathBuf};

type R<T> = Result<T, McpError>;

const MAX_SHEETS: usize = 500;

/// One sheet of the hierarchy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sheet {
    /// Names from the root on; empty for the root.
    pub(crate) names: Vec<String>,
    pub(crate) page: String,
}

impl Sheet {
    /// `/`, `/power/`
    pub(crate) fn path(&self) -> String {
        self.names.iter().fold("/".to_owned(), |p, n| p + n + "/")
    }

    /// Name of its SVG file without the ending, with one sign for all that a system may refuse.
    pub(crate) fn stem(&self, root: &str) -> String {
        let names = self.names.iter().map(String::as_str);
        plain(
            &std::iter::once(root)
                .chain(names)
                .collect::<Vec<_>>()
                .join("-"),
        )
    }
}

pub(crate) fn plain(name: &str) -> String {
    name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '%'], "_")
}

pub(crate) fn listed(sheets: &[Sheet]) -> String {
    let one = |s: &Sheet| format!("{} (page {})", s.path(), s.page);
    sheets.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// A sheet file that cannot be read.
pub(crate) struct BadSheet {
    pub(crate) file: PathBuf,
    pub(crate) reason: String,
}

/// The saved schematic: its sheets in the order of the pages, and its files.
#[derive(Default)]
pub(crate) struct Schematic {
    pub(crate) sheets: Vec<Sheet>,
    pub(crate) files: Vec<PathBuf>,
    /// Pages of the sheets below the root in files of KiCad 6 and 7: UUIDs without the root.
    old_pages: Vec<(String, String)>,
}

/// `path` without `.` and `..`.
pub(crate) fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Part::CurDir => {}
            Part::ParentDir => {
                out.pop();
            }
            p => out.push(p),
        }
    }
    out
}

impl Schematic {
    pub(crate) fn read(root: &Path) -> Result<Self, BadSheet> {
        let mut s = Self::default();
        s.add(root, &[], None, &mut Vec::new())?;
        // The order of the hierarchy counts among equal pages.
        let page = |s: &Sheet| s.page.parse::<u64>().unwrap_or(u64::MAX);
        s.sheets.sort_by_key(page);
        Ok(s)
    }

    /// Add the sheet `names` in `file` and the sheets in it. `place`: path of UUIDs and page.
    fn add(
        &mut self,
        file: &Path,
        names: &[String],
        place: Option<(String, String)>,
        above: &mut Vec<PathBuf>,
    ) -> Result<(), BadSheet> {
        let bad = |reason: &str| BadSheet {
            file: file.to_owned(),
            reason: reason.to_owned(),
        };
        if above.iter().any(|f| f == file) {
            return Err(bad("the sheet contains itself"));
        }
        if self.sheets.len() >= MAX_SHEETS {
            return Err(bad("more than 500 sheets"));
        }
        let text = std::fs::read_to_string(file).map_err(|e| bad(&e.to_string()))?;
        let doc = sexpr::parse(&text).map_err(|e| bad(&e))?;
        if doc.head() != Some("kicad_sch") {
            return Err(bad("no kicad_sch"));
        }
        let (at, page) = place.unwrap_or_else(|| {
            let uuid = doc.child("uuid").and_then(|u| u.str_arg(0));
            let list = doc.child("sheet_instances");
            let page = list.and_then(|l| page_at(l, "/"));
            let page = page.unwrap_or_else(|| "1".to_owned());
            for entry in list.into_iter().flat_map(|l| l.children("path")) {
                let page = entry.child("page").and_then(|p| p.str_arg(0));
                if let (Some(path), Some(page)) = (entry.str_arg(0), page) {
                    self.old_pages.push((path.to_owned(), page.to_owned()));
                }
            }
            (format!("/{}", uuid.unwrap_or_default()), page)
        });
        if !self.files.iter().any(|f| f == file) {
            self.files.push(file.to_owned());
        }
        self.sheets.push(Sheet {
            names: names.to_vec(),
            page,
        });
        above.push(file.to_owned());
        for sheet in doc.children("sheet") {
            // With a space: KiCad 6 and 7.
            let property = |names: [&str; 2]| {
                let mut all = sheet.children("property");
                all.find(|p| p.str_arg(0).is_some_and(|n| names.contains(&n)))?
                    .str_arg(1)
            };
            let name = property(["Sheetname", "Sheet name"]);
            let below = property(["Sheetfile", "Sheet file"]);
            let (Some(name), Some(below)) = (name, below) else {
                return Err(bad("a sheet without name or file"));
            };
            let uuid = sheet.child("uuid").and_then(|u| u.str_arg(0));
            let next = format!("{at}/{}", uuid.unwrap_or_default());
            let instances = sheet.child("instances").into_iter();
            let page = instances
                .flat_map(|i| i.children("project"))
                .find_map(|p| page_at(p, &at))
                .or_else(|| {
                    let old = next.get(1..)?.split_once('/')?.1;
                    let mut all = self.old_pages.iter();
                    Some(all.find(|p| p.0.trim_start_matches('/') == old)?.1.clone())
                });
            let next = (next, page.unwrap_or_default());
            let path = normal(&file.parent().unwrap_or(Path::new("")).join(below));
            let mut names = names.to_vec();
            names.push(name.to_owned());
            self.add(&path, &names, Some(next), above)?;
        }
        above.pop();
        Ok(())
    }

    /// Copy the files below `to`, with the project file and drawing sheets next to the root; the
    /// copy of the root.
    pub(crate) fn copy(&self, to: &Path) -> R<PathBuf> {
        let root = &self.files[0];
        let folder = |f: &Path| f.parent().unwrap_or(Path::new("")).to_owned();
        let mut base = folder(root);
        while !self.files.iter().all(|f| f.starts_with(&base)) {
            if !base.pop() {
                break;
            }
        }
        let mut files = self.files.clone();
        let beside_root = ["kicad_pro", "kicad_dru"].map(|e| root.with_extension(e));
        files.extend(beside_root.into_iter().filter(|p| p.is_file()));
        let beside = std::fs::read_dir(folder(root))
            .into_iter()
            .flatten()
            .flatten();
        let sheets = beside.map(|e| e.path());
        files.extend(sheets.filter(|p| p.extension() == Some(OsStr::new("kicad_wks"))));
        let failed = |file: &Path, e: std::io::Error| {
            McpError::check_failed(format!("cannot copy {}: {e}", file.display()))
        };
        for file in &files {
            // Another drive on Windows: `kicad-cli` reads the original by its absolute name.
            let Ok(place) = file.strip_prefix(&base) else {
                continue;
            };
            let place = to.join(place);
            std::fs::create_dir_all(folder(&place))
                .and_then(|()| std::fs::copy(file, &place).map(|_| ()))
                .map_err(|e| failed(file, e))?;
        }
        let root_copy = to.join(root.strip_prefix(&base).unwrap_or(root));
        let copy = folder(&root_copy);
        // The libraries stay where they are: the tables of the copy name them by the folder of the
        // project.
        let project = folder(root).to_string_lossy().replace('\\', "/");
        for name in ["sym-lib-table", "fp-lib-table"] {
            let file = folder(root).join(name);
            if file.is_file() {
                let text = std::fs::read_to_string(&file).map_err(|e| failed(&file, e))?;
                let text = text.replace("${KIPRJMOD}", &project);
                std::fs::write(copy.join(name), text).map_err(|e| failed(&file, e))?;
            }
        }
        Ok(root_copy)
    }
}

/// `page` of the entry `(path "<path>" (page "<page>"))` of `list`.
fn page_at(list: &Sx, path: &str) -> Option<String> {
    let mut all = list.children("path");
    let entry = all.find(|p| p.str_arg(0) == Some(path))?;
    Some(entry.child("page")?.str_arg(0)?.to_owned())
}

/// Error of a sheet file that cannot be read: KiCad's own text when it cannot read it either.
/// `kicad-cli` draws a schematic with a broken sheet below the root without a word.
pub(crate) fn broken(cfg: &CheckConfig, cli: &Path, tmp: &Path, bad: &BadSheet) -> McpError {
    let name = bad.file.file_name().unwrap_or_default();
    let copy = tmp.join(name);
    if std::fs::copy(&bad.file, &copy).is_ok() {
        let out = tmp.join("svg");
        let args = svg_args("sch", &[], &out, &copy);
        if let Err(e) = checks::run_checked(cfg, "kicad-cli", cli, &args, tmp, &[0]) {
            let text = format!("cannot read sheet {}: {}", bad.file.display(), e.message);
            return McpError { message: text, ..e };
        }
    }
    McpError::check_failed(format!(
        "cannot read sheet {}: {}",
        bad.file.display(),
        bad.reason
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::checks::TempDir;

    fn pages(root: &str, below: &str) -> Result<Vec<(String, String)>, String> {
        let d = TempDir::create(&std::env::temp_dir(), "schematic").unwrap();
        std::fs::write(d.0.join("a.kicad_sch"), root).unwrap();
        std::fs::write(d.0.join("b.kicad_sch"), below).unwrap();
        let s = Schematic::read(&d.0.join("a.kicad_sch")).map_err(|b| b.reason)?;
        assert_eq!(s.files, [d.0.join("a.kicad_sch"), d.0.join("b.kicad_sch")]);
        Ok(s.sheets
            .iter()
            .map(|s| (s.path(), s.page.clone()))
            .collect())
    }

    /// KiCad 6 and 7: names with a space, all pages in the root. KiCad 8 and later: the page is at
    /// the sheet. The order is that of the pages.
    #[test]
    fn sheets_of_old_and_new_files() {
        let sheet = |uuid: &str, name: &str, space: &str, more: &str| {
            format!(
                "(sheet (uuid \"{uuid}\") (property \"Sheet{space}name\" \"{name}\") \
                 (property \"Sheet{space}file\" \"b.kicad_sch\"){more})"
            )
        };
        let old = format!(
            "(kicad_sch (uuid \"r\") {} {} (sheet_instances (path \"/\" (page \"1\")) \
             (path \"/x\" (page \"3\")) (path \"/y\" (page \"2\"))))",
            sheet("x", "one", " ", ""),
            sheet("y", "two", " ", "")
        );
        let page = |n: u8| {
            format!("(instances (project \"\" (path \"/other\" (page \"9\")) (path \"/r\" (page \"{n}\"))))")
        };
        let new = format!(
            "(kicad_sch (uuid \"r\") {} {} (sheet_instances (path \"/\" (page \"1\"))))",
            sheet("x", "one", "", &page(3)),
            sheet("y", "two", "", &page(2))
        );
        let want =
            [("/", "1"), ("/two/", "2"), ("/one/", "3")].map(|(p, n)| (p.to_owned(), n.to_owned()));
        assert_eq!(pages(&old, "(kicad_sch)").unwrap(), want);
        assert_eq!(pages(&new, "(kicad_sch)").unwrap(), want);
        assert_eq!(pages(&new, "(kicad_pcb)"), Err("no kicad_sch".to_owned()));
        let bare = new.replace("Sheetfile", "File");
        let text = "a sheet without name or file";
        assert_eq!(pages(&bare, "(kicad_sch)"), Err(text.to_owned()));
    }

    #[test]
    fn dots_in_a_path_are_resolved() {
        assert_eq!(normal(Path::new("a/./b/../c")), Path::new("a/c"));
        // Nothing to go up to: the `..` is dropped.
        assert_eq!(normal(Path::new("../x")), Path::new("x"));
    }

    #[test]
    fn a_sheet_file_name_has_no_sign_that_a_system_refuses() {
        let s = Sheet {
            names: vec!["a/b".to_owned(), "c:d?".to_owned()],
            page: "2".to_owned(),
        };
        assert_eq!(s.stem("top"), "top-a_b-c_d_");
        assert_eq!(s.path(), "/a/b/c:d?/");
        assert_eq!(listed(&[s]), "/a/b/c:d?/ (page 2)");
        assert_eq!(listed(&[]), "");
    }

    #[test]
    fn a_missing_sheet_file_is_named() {
        let d = TempDir::create(&std::env::temp_dir(), "schematic-miss").unwrap();
        let root = d.0.join("a.kicad_sch");
        let sheet =
            "(sheet (property \"Sheetname\" \"s\") (property \"Sheetfile\" \"no.kicad_sch\"))";
        std::fs::write(&root, format!("(kicad_sch {sheet})")).unwrap();
        let bad = Schematic::read(&root).err().unwrap();
        assert_eq!(bad.file, d.0.join("no.kicad_sch"));
    }
}
