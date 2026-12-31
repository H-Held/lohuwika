// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! No output of a command replaces one of its inputs or another output (LoHuWiKa#271). Checked
//! before anything is written; no protection against files that change in between.

use std::collections::hash_map::{Entry, HashMap};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use lohuwika_layout::config::{DEFAULT_NAME, OLD_DEFAULT_NAME};
use lohuwika_libformat::stimulus::{self, Mode};
use lohuwika_spice::board::BoardLine;
use lohuwika_spice::lexer::Line;
use lohuwika_spice::netlist::{read_spice_file, take_file_read_time, ReadOptions};

use crate::{cache, fft_cmd, many_file};

/// Links followed from a file that does not exist yet.
const MAX_LINKS: usize = 40;

/// One file, however its path is written.
#[derive(Debug, PartialEq, Eq, Hash)]
enum Identity {
    /// Device and inode: also hard links and names on a file system without upper and lower case.
    #[cfg(unix)]
    Node(u64, u64),
    /// Path from the system; on Windows also with the upper and lower case of the disk.
    Path(PathBuf),
}

#[cfg(unix)]
fn existing(_: &Path, m: &fs::Metadata) -> Option<Identity> {
    use std::os::unix::fs::MetadataExt;
    Some(Identity::Node(m.dev(), m.ino()))
}

#[cfg(not(unix))]
fn existing(path: &Path, _: &fs::Metadata) -> Option<Identity> {
    fs::canonicalize(path).ok().map(Identity::Path)
}

/// Real path of `folder`. Names that are not there yet stay: `--png-dir` makes its folder.
fn real_folder(folder: &Path) -> Option<PathBuf> {
    for known in folder.ancestors() {
        let there = if known.as_os_str().is_empty() {
            Path::new(".")
        } else {
            known
        };
        let mut real = match fs::canonicalize(there) {
            Ok(real) => real,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        for part in folder.strip_prefix(known).ok()?.components() {
            match part {
                Component::ParentDir => {
                    real.pop();
                }
                Component::Normal(name) => real.push(name),
                _ => {}
            }
            // `new/../old`: old may be there, and may be a link.
            real = fs::canonicalize(&real).unwrap_or(real);
        }
        return Some(real);
    }
    None
}

/// `None`: no regular file and none that could be made (device, pipe, folder).
/// `/dev/stdout` may be a regular file, but the shell chose it; `/dev/shm` holds normal files.
fn identity(path: &Path) -> Option<Identity> {
    const STREAMS: [&str; 5] = [
        "/dev/stdin",
        "/dev/stdout",
        "/dev/stderr",
        "/dev/fd",
        "/proc",
    ];
    if path.as_os_str().is_empty() || (cfg!(unix) && STREAMS.iter().any(|s| path.starts_with(s))) {
        return None;
    }
    match fs::metadata(path) {
        Ok(m) if m.is_file() => return existing(path, &m),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        _ => return None,
    }
    // Not there yet, or behind a folder that is not there yet: its folder and its name. A link
    // that leads nowhere makes its target.
    let mut path = path.to_owned();
    for _ in 0..MAX_LINKS {
        let folder = real_folder(path.parent()?)?;
        let real = folder.join(path.file_name()?);
        match fs::metadata(&real) {
            Ok(m) if m.is_file() => return existing(&real, &m),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => return None,
        }
        let Ok(target) = fs::read_link(&real) else {
            return Some(Identity::Path(real));
        };
        path = folder.join(target);
    }
    None
}

/// Both paths lead to one file.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    identity(a).is_some_and(|a| identity(b) == Some(a))
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|e| e.path()).collect()
}

/// The measurement file of a `.stim` line. With `{...}` in its name every file that it can mean.
fn measured_files(line: &Line) -> Vec<PathBuf> {
    let mut words = line.orig.split_ascii_whitespace();
    if !words
        .next()
        .is_some_and(|w| w.eq_ignore_ascii_case(".stim"))
    {
        return Vec::new();
    }
    // Behind the instance and the drive, as written: a name in quotes may have blanks.
    let mut rest = line.orig.trim_start();
    for _ in 0..3 {
        rest = rest
            .split_once(|c: char| c.is_ascii_whitespace())
            .map_or("", |(_, r)| r.trim_start());
    }
    let Ok(Mode::Pwl { file, .. }) = stimulus::parse(rest) else {
        return Vec::new();
    };
    let path = Path::new(&line.loc.file).with_file_name(file);
    let name = path.file_name().and_then(OsStr::to_str).unwrap_or_default();
    let (Some((start, _)), Some((_, end))) = (name.split_once('{'), name.rsplit_once('}')) else {
        return vec![path];
    };
    let mut files = files_in(&Path::new(".").join(path.with_file_name("")));
    let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned());
    files.retain(|p| name(p).is_some_and(|n| n.starts_with(start) && n.ends_with(end)));
    files
}

/// What the include lines of a netlist bring in.
struct Included {
    netlist: String,
    /// Included files, also of included files.
    files: Vec<String>,
    /// Measurement files of `.stim` lines (LoHuWiKa#286).
    measured: Vec<PathBuf>,
    /// `.board` lines (LoHuWiKa#178).
    boards: Vec<BoardLine>,
    /// `.fft` lines in all files.
    ffts: usize,
}

/// Inputs and outputs of one call. Give the outputs first: inputs that cost time to find are
/// looked for only when an output replaces a file.
#[derive(Default)]
pub(crate) struct Files {
    /// What it is, its path.
    inputs: Vec<(&'static str, PathBuf)>,
    /// Its option, its path.
    outputs: Vec<(&'static str, PathBuf)>,
    /// Kept, so that the files are read only once for the check.
    included: Option<Included>,
}

impl Files {
    /// An empty path is no output.
    pub(crate) fn output(mut self, option: &'static str, path: impl AsRef<Path>) -> Self {
        self.outputs.push((option, path.as_ref().to_owned()));
        self
    }

    /// An empty path is no input.
    pub(crate) fn input(mut self, what: &'static str, path: impl AsRef<Path>) -> Self {
        self.inputs.push((what, path.as_ref().to_owned()));
        self
    }

    /// The config file that a tool with a board reads: `explicit`, else the first of `names`
    /// next to the board that is there.
    pub(crate) fn config(self, explicit: Option<&Path>, board: &Path, names: [&str; 2]) -> Self {
        let [new, old] = names.map(|n| board.with_file_name(n));
        let default = if !new.is_file() && old.is_file() {
            old
        } else {
            new
        };
        self.input("the config file", explicit.unwrap_or(&default))
    }

    /// `None`: `netlist` names no include, no stimulus and no board. Only files that name one are read
    /// twice.
    fn included(&mut self, netlist: &str) -> Option<&Included> {
        if self.included.as_ref().is_some_and(|i| i.netlist != netlist) {
            self.included = None;
        }
        if self.included.is_none() && has(netlist, &[b".inc", b".lib", b".stim", b".board"]) {
            let deck = read_spice_file(netlist, &ReadOptions::default());
            // Not the reading of the run (`--timing`).
            let _ = take_file_read_time();
            let fft = |text: &str| text.split_whitespace().next() == Some(".fft");
            self.included = Some(Included {
                netlist: netlist.to_owned(),
                measured: deck.lines.iter().flat_map(measured_files).collect(),
                ffts: deck.lines.iter().filter(|l| fft(&l.text)).count(),
                boards: deck.boards,
                files: deck.files.into_iter().skip(1).collect(),
            });
        }
        self.included.as_ref()
    }

    /// `netlist`, the files it includes, its project file and the files of the part libraries.
    pub(crate) fn netlist(mut self, netlist: &str, libraries: &[String]) -> Self {
        self = self
            .input("the netlist", netlist)
            .input("the project file", cache::sidecar_path(netlist));
        let replaced: Vec<PathBuf> = self
            .outputs
            .iter()
            .filter(|(_, p)| identity(p).is_some() && p.is_file())
            .filter_map(|(_, p)| fs::canonicalize(p).ok())
            .collect();
        if replaced.is_empty() {
            return self;
        }
        let included = self.included(netlist);
        let (files, measured, boards) = included.map_or_else(Default::default, |i| {
            (i.files.clone(), i.measured.clone(), i.boards.clone())
        });
        for b in boards {
            self = self.input("the board of the netlist", &b.board).config(
                b.config.as_deref(),
                &b.board,
                [DEFAULT_NAME, OLD_DEFAULT_NAME],
            );
        }
        for f in files {
            self = self.input("a file the netlist includes", f);
        }
        for f in measured {
            self = self.input("a file of a '.stim' line", f);
        }
        let folders: Vec<PathBuf> = libraries
            .iter()
            .filter_map(|d| fs::canonicalize(d).ok())
            .collect();
        let toml = |p: &Path| p.extension() == Some(OsStr::new("toml"));
        let inside = |p: &PathBuf| toml(p) || folders.iter().any(|d| p.starts_with(d));
        if !folders.is_empty() && replaced.iter().any(inside) {
            for f in cache::library_files(libraries) {
                if f.file_name() == Some(OsStr::new("library.toml")) {
                    for p in files_in(&f.with_file_name("profiles")) {
                        self = self.input("a file of a part library", p);
                    }
                }
                self = self.input("a file of a part library", f);
            }
        }
        self
    }

    /// The spectra of `--fft-out <file>`: `<file>`, `<file>-2` and so on.
    pub(crate) fn spectra(mut self, out: &str, netlist: &str) -> Self {
        if !out.is_empty() {
            let ffts = match self.included(netlist) {
                Some(i) => i.ffts,
                None => count(netlist, b".fft"),
            };
            for k in 0..ffts.max(1) {
                self = self.output("--fft-out", fft_cmd::file(out, k));
            }
        }
        self
    }

    /// `-o <file>`, or of `-o <dir>/` the files `<dir>/<run>.<ending>` that are there or have the
    /// name of an output given so far. Give it before the netlist.
    pub(crate) fn waveform(mut self, output: &str, ending: &str) -> Self {
        if !many_file::is_dir(output) {
            return self.output("-o", output);
        }
        let run = |p: &Path| p.file_stem()?.to_str()?.parse::<usize>().ok();
        let given = self.outputs.iter().filter_map(|(_, p)| run(p));
        let mut runs: Vec<usize> = given.collect();
        if let Ok(folder) = fs::read_dir(output) {
            runs.extend(folder.flatten().filter_map(|e| run(&e.path())));
        }
        runs.retain(|&r| r > 0);
        runs.sort_unstable();
        runs.dedup();
        for r in runs {
            self = self.output("-o", Path::new(output).join(format!("{r}.{ending}")));
        }
        self
    }

    /// Text of the usage error when an output is an input or another output.
    pub(crate) fn clash(&self) -> Option<String> {
        // The first one names the file.
        let mut inputs = HashMap::new();
        for (what, path) in &self.inputs {
            if let Some(id) = identity(path) {
                inputs.entry(id).or_insert(*what);
            }
        }
        let mut seen: HashMap<Identity, &str> = HashMap::new();
        for (option, path) in &self.outputs {
            let Some(id) = identity(path) else {
                continue;
            };
            let shown = path.display();
            if let Some(what) = inputs.get(&id) {
                return Some(format!("{option}: '{shown}' is {what}"));
            }
            match seen.entry(id) {
                // Runs of an earlier call may be hard links to one file.
                Entry::Occupied(other) if *other.get() == "-o" && *option == "-o" => {}
                Entry::Occupied(other) => {
                    let other = other.get();
                    return Some(format!(
                        "{other} and {option} write the same file '{shown}'"
                    ));
                }
                Entry::Vacant(new) => {
                    new.insert(option);
                }
            }
        }
        None
    }
}

/// How often the regular file `path` holds `word` (lower case), upper and lower case the same.
fn count(path: &str, word: &[u8]) -> usize {
    if !Path::new(path).is_file() {
        return 0;
    }
    let text = fs::read(path).unwrap_or_default();
    text.windows(word.len())
        .filter(|w| w.eq_ignore_ascii_case(word))
        .count()
}

fn has(path: &str, words: &[&[u8]]) -> bool {
    words.iter().any(|w| count(path, w) > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stimulus_file_is_next_to_the_netlist_that_names_it() {
        let line = |orig: &str| Line {
            orig: orig.to_owned(),
            text: orig.to_ascii_lowercase(),
            loc: lohuwika_spice::lexer::SourceLoc {
                file: "dir/a.cir".to_owned(),
                line: 1,
                col: 1,
            },
        };
        let got = measured_files(&line(".STIM XF1 t_ambient pwl file=m.csv col=T(J3)"));
        assert_eq!(got, [Path::new("dir").join("m.csv")]);
        for other in ["R1 a 0 1k", ".stimulus x1", ".stim x1 pwm dc 1", ""] {
            assert!(measured_files(&line(other)).is_empty(), "{other}");
        }
    }

    #[test]
    fn two_outputs_of_one_new_file_clash_but_empty_paths_do_not() {
        let files = Files::default()
            .output("--json", "no-such-file.tmp")
            .output("--png", "./no-such-file.tmp");
        let want = format!(
            "--json and --png write the same file '{}'",
            Path::new("./no-such-file.tmp").display()
        );
        assert_eq!(files.clash(), Some(want));
        let empty = Files::default()
            .output("--json", "")
            .output("--png", "")
            .input("the netlist", "");
        assert_eq!(empty.clash(), None);
    }

    #[test]
    fn an_output_that_is_an_input_names_the_input() {
        let files = Files::default()
            .output("-o", "Cargo.toml")
            .input("the netlist", "Cargo.toml")
            .input("the limit file", "Cargo.toml");
        assert_eq!(
            files.clash(),
            Some("-o: 'Cargo.toml' is the netlist".to_owned())
        );
        assert!(!same_file(Path::new("Cargo.toml"), Path::new("src")));
        assert!(!same_file(Path::new(""), Path::new("")));
    }
}
