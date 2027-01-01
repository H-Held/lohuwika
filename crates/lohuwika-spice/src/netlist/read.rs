// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Netlist reading: title, continuation lines, includes with placeholders, `.lib`
//! sections, `.control` blocks and `.end`. Port of the reader part of
//! `engine/src/io/spice_netlist.cpp` / `spice_lexer.cpp`.

use std::cell::{Cell, RefCell};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use super::model::{Deck, ReadOptions, ReportItem, ReportKind};
use crate::board::{self, BoardLine};
use crate::lexer::{first_word, logical_lines, lower, path_argument, trim, Line};

/// Reader state over the include tree.
struct Reader<'o> {
    opt: &'o ReadOptions,
    deck: Deck,
    in_control: bool,
}

impl Reader<'_> {
    fn note(
        &mut self,
        loc: &crate::lexer::SourceLoc,
        element: &str,
        feature: String,
        kind: ReportKind,
        reason: String,
    ) {
        self.deck.report.push(ReportItem {
            file: loc.file.clone(),
            line: loc.line,
            element: element.to_owned(),
            feature,
            kind,
            reason,
        });
    }

    /// Replace `@NAME@` placeholders and resolve the path against `base`.
    fn resolve_path(&mut self, raw: &str, base: &str, l: &Line) -> String {
        let mut p = raw.to_owned();
        let mut at = 0;
        while let Some(rel) = p[at..].find('@') {
            let start = at + rel;
            let Some(rel_end) = p[start + 1..].find('@') else {
                break;
            };
            let end = start + 1 + rel_end;
            let key = lower(&p[start + 1..end]);
            let found = self
                .opt
                .path_vars
                .iter()
                .find(|(k, _)| lower(k) == key)
                .map(|(_, v)| v.clone());
            match found {
                Some(value) => {
                    p.replace_range(start..=end, &value);
                    at = start + value.len();
                }
                None => {
                    self.note(
                        &l.loc,
                        "",
                        format!("placeholder @{key}@"),
                        ReportKind::Unsupported,
                        "placeholder without a value (ReadOptions::path_vars)".to_owned(),
                    );
                    at = end + 1;
                }
            }
        }
        let path = PathBuf::from(&p);
        let full = if path.is_relative() {
            PathBuf::from(base).join(path)
        } else {
            path
        };
        lexically_normal(&full).to_string_lossy().into_owned()
    }

    /// Process the logical lines of one file. With `section` non-empty only the lines of
    /// that `.lib` section are taken.
    fn process(&mut self, lines: &[Line], dir: &str, depth: usize, section: &str) {
        let mut in_section = section.is_empty();
        // > 0 while inside a `.lib` section that was not requested.
        let mut skip_section = 0usize;
        for l in lines {
            let cmd = first_word(&l.text);
            if self.in_control {
                if cmd == ".endc" {
                    self.in_control = false;
                } else {
                    self.deck.control.push(l.clone());
                }
                continue;
            }
            if cmd == ".lib" {
                let (arg, rest) = path_argument(&l.orig);
                if rest.is_empty() {
                    // Section start `.lib name`.
                    if !section.is_empty()
                        && !in_section
                        && skip_section == 0
                        && lower(&arg) == section
                    {
                        in_section = true;
                    } else {
                        if section.is_empty() && skip_section == 0 {
                            self.note(
                                &l.loc,
                                "",
                                format!(".lib {}", lower(&arg)),
                                ReportKind::Note,
                                "section skipped, not requested".to_owned(),
                            );
                        }
                        skip_section += 1;
                    }
                    continue;
                }
                if !in_section || skip_section > 0 {
                    continue;
                }
                self.include(l, &arg, &lower(trim(&rest)), dir, depth);
                continue;
            }
            if cmd == ".endl" {
                if skip_section > 0 {
                    skip_section -= 1;
                } else if !section.is_empty() && in_section {
                    return; // end of the requested section
                }
                continue;
            }
            if !in_section || skip_section > 0 {
                continue;
            }
            if cmd == ".include" || cmd == ".inc" {
                let (path, _) = path_argument(&l.orig);
                self.include(l, &path, "", dir, depth);
                continue;
            }
            if cmd == ".control" {
                self.in_control = true;
                continue;
            }
            if cmd == ".end" {
                return;
            }
            if cmd == ".board" {
                // Here the folder of the file is known. `board::resolve` names a bad line.
                if let Ok(line) = board::written(l) {
                    let path = |s: &mut Self, p: &str| PathBuf::from(s.resolve_path(p, dir, l));
                    let board = BoardLine {
                        board: path(self, &line.board),
                        config: line.config.map(|c| path(self, &c)),
                        parasitics: line.parasitics,
                        coupling: line.coupling,
                        loc: l.loc.clone(),
                    };
                    self.deck.boards.push(board);
                }
            }
            self.deck.lines.push(l.clone());
        }
        if !section.is_empty() && !in_section && !lines.is_empty() {
            let loc = lines[0].loc.clone();
            self.note(
                &loc,
                "",
                format!(".lib {section}"),
                ReportKind::Unsupported,
                format!("section not found in {}", loc.file),
            );
        }
    }

    /// Read an included file (whole, or one `.lib` section of it).
    fn include(&mut self, l: &Line, raw: &str, section: &str, dir: &str, depth: usize) {
        let path = self.resolve_path(raw, dir, l);
        if depth + 1 > self.opt.max_include_depth {
            self.note(
                &l.loc,
                "",
                ".include".to_owned(),
                ReportKind::Unsupported,
                format!("include depth exceeded: {path}"),
            );
            return;
        }
        let content = match read_timed(&path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(_) => {
                self.note(
                    &l.loc,
                    "",
                    format!(".include {raw}"),
                    ReportKind::Unsupported,
                    format!("file not found: {path}"),
                );
                return;
            }
        };
        self.deck.files.push(path.clone());
        let lines = logical_lines(&content, &path, false, None);
        let parent = parent_dir(&path);
        self.process(&lines, &parent, depth + 1, section);
    }
}

thread_local! {
    /// Time this thread spent reading netlist files, see [`take_file_read_time`].
    static FILE_READ: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    /// Lines of a project file for one netlist, see [`with_project_lines`].
    static PROJECT_LINES: RefCell<Option<ProjectLines>> = const { RefCell::new(None) };
}

/// Lines that a project file (`<name>.lohuwika.toml`, LoHuWiKa#335) adds to a netlist.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectLines {
    /// Netlist path, exactly as given to [`read_spice_file`].
    pub netlist: String,
    /// The project file; its lines count as lines of the netlist file.
    pub file: String,
    /// The lines, as if written at the end of the netlist file (before `.end`).
    pub lines: Vec<Line>,
}

/// Run `f` with `lines` added to every [`read_spice_file`] of `lines.netlist` on this thread,
/// and the project file added to [`Deck::files`]. Other threads and other files read as before.
///
/// ```
/// use lohuwika_spice::lexer::{Line, SourceLoc};
/// use lohuwika_spice::netlist::{read_spice_file, with_project_lines, ProjectLines, ReadOptions};
/// let dir = std::env::temp_dir().join(format!("lohuwika-doc-overlay-{}", std::process::id()));
/// std::fs::create_dir_all(&dir).unwrap();
/// let cir = dir.join("a.cir").to_string_lossy().into_owned();
/// std::fs::write(&cir, "t\nV1 a 0 1\n.end\n").unwrap();
/// let loc = SourceLoc { file: "a.lohuwika.toml".into(), line: 3, col: 1 };
/// let line = Line { loc, text: "r1 a 0 1k".into(), orig: "R1 a 0 1k".into() };
/// let lines = ProjectLines { netlist: cir.clone(), file: "a.lohuwika.toml".into(), lines: vec![line] };
/// let deck = with_project_lines(lines, || read_spice_file(&cir, &ReadOptions::default()));
/// assert_eq!(deck.lines.len(), 2);
/// assert_eq!(deck.files[1], "a.lohuwika.toml");
/// assert_eq!(read_spice_file(&cir, &ReadOptions::default()).lines.len(), 1);
/// std::fs::remove_dir_all(&dir).unwrap();
/// ```
pub fn with_project_lines<R>(lines: ProjectLines, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<ProjectLines>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let old = self.0.take();
            PROJECT_LINES.with(|p| *p.borrow_mut() = old);
        }
    }
    let old = PROJECT_LINES.with(|p| p.borrow_mut().replace(lines));
    let _restore = Restore(old);
    f()
}

/// The project lines of this thread when they belong to `netlist`.
pub fn project_lines(netlist: &str) -> Option<ProjectLines> {
    PROJECT_LINES.with(|p| p.borrow().clone().filter(|l| l.netlist == netlist))
}

/// True when `file` is a project file (`.lohuwika.toml`, `.mspice.toml`): its lines count as
/// lines of the netlist file, for example for `.step` (LoHuWiKa#335).
pub(crate) fn is_project_file(file: &str) -> bool {
    file.ends_with(".lohuwika.toml") || file.ends_with(".mspice.toml")
}

fn add_project_lines(path: &str, deck: &mut Deck) {
    if let Some(p) = project_lines(path) {
        deck.lines.extend(p.lines);
        deck.files.push(p.file);
    }
}

/// `std::fs::read`, its time added to [`take_file_read_time`].
fn read_timed(path: &str) -> std::io::Result<Vec<u8>> {
    let start = Instant::now();
    let content = std::fs::read(path);
    FILE_READ.set(FILE_READ.get() + start.elapsed());
    content
}

/// Time this thread spent reading netlist and include files since the last call
/// (`lohuwika run --timing`).
///
/// ```
/// let _ = lohuwika_spice::netlist::take_file_read_time();
/// assert_eq!(lohuwika_spice::netlist::take_file_read_time(), std::time::Duration::ZERO);
/// ```
pub fn take_file_read_time() -> Duration {
    FILE_READ.take()
}

/// Directory part of a path text (empty for a bare file name).
fn parent_dir(path: &str) -> String {
    Path::new(path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Lexical normalisation as `std::filesystem::path::lexically_normal`: drops `.`, resolves
/// `..` against preceding names.
fn lexically_normal(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

/// Read netlist text. The first line is the title. Includes resolve against `base_dir`;
/// `name` is the file name used in locations.
///
/// ```
/// use lohuwika_spice::netlist::{read_spice_text, ReadOptions};
/// let deck = read_spice_text("title\nR1 a 0 1k\n.end\nR2 b 0 1", ".", "<text>", &ReadOptions::default());
/// assert_eq!(deck.title, "title");
/// assert_eq!(deck.lines.len(), 1);
/// assert_eq!(deck.lines[0].text, "r1 a 0 1k");
/// ```
pub fn read_spice_text(text: &str, base_dir: &str, name: &str, opt: &ReadOptions) -> Deck {
    let mut title = String::new();
    let lines = logical_lines(text, name, true, Some(&mut title));
    let mut r = Reader {
        opt,
        deck: Deck {
            title,
            files: vec![name.to_owned()],
            ..Deck::default()
        },
        in_control: false,
    };
    r.process(&lines, base_dir, 0, "");
    if r.in_control {
        r.deck.report.push(ReportItem {
            file: name.to_owned(),
            line: 0,
            element: String::new(),
            feature: ".control".to_owned(),
            kind: ReportKind::Note,
            reason: ".endc missing".to_owned(),
        });
    }
    r.deck
}

/// Read a netlist file. Problems (missing includes, unknown `.lib` sections, ...) are in
/// [`Deck::report`]; an unreadable top file gives an empty deck with one entry.
///
/// ```no_run
/// use lohuwika_spice::netlist::{read_spice_file, ReadOptions};
/// let deck = read_spice_file("basic.cir", &ReadOptions::default());
/// println!("{} lines, {} problems", deck.lines.len(), deck.report.len());
/// ```
pub fn read_spice_file(path: &str, opt: &ReadOptions) -> Deck {
    match read_timed(path) {
        Ok(bytes) => {
            let content = String::from_utf8_lossy(&bytes).into_owned();
            let dir = parent_dir(path);
            let base = if dir.is_empty() { "." } else { dir.as_str() };
            let mut deck = read_spice_text(&content, base, path, opt);
            add_project_lines(path, &mut deck);
            deck
        }
        Err(_) => Deck {
            files: vec![path.to_owned()],
            report: vec![ReportItem {
                file: path.to_owned(),
                line: 0,
                element: String::new(),
                feature: "file".to_owned(),
                kind: ReportKind::Unsupported,
                reason: format!("file not readable: {path}"),
            }],
            ..Deck::default()
        },
    }
}
