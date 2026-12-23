// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! No output of a command replaces one of its inputs or another output (LoHuWiKa#271). Checked
//! before anything is written; no protection against files that change in between.

use std::collections::hash_map::{Entry, HashMap};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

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

/// `None`: no regular file and none that could be made (device, pipe, folder, missing folder).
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
    // Not there yet: its folder and its name. A link that leads nowhere makes its target.
    let mut path = path.to_owned();
    for _ in 0..MAX_LINKS {
        let folder = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        let Ok(target) = fs::read_link(&path) else {
            let folder = fs::canonicalize(folder).ok()?;
            return Some(Identity::Path(folder.join(path.file_name()?)));
        };
        path = folder.join(target);
    }
    None
}

/// Both paths lead to one file.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    identity(a).is_some_and(|a| identity(b) == Some(a))
}

/// What the include lines of a netlist bring in.
struct Included {
    netlist: String,
    /// Included files, also of included files.
    files: Vec<String>,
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

    /// `None`: `netlist` names no include. Only files that name one are read twice.
    fn included(&mut self, netlist: &str) -> Option<&Included> {
        if self.included.as_ref().is_some_and(|i| i.netlist != netlist) {
            self.included = None;
        }
        if self.included.is_none() && has(netlist, &[b".inc", b".lib"]) {
            let deck = read_spice_file(netlist, &ReadOptions::default());
            // Not the reading of the run (`--timing`).
            let _ = take_file_read_time();
            let fft = |text: &str| text.split_whitespace().next() == Some(".fft");
            self.included = Some(Included {
                netlist: netlist.to_owned(),
                ffts: deck.lines.iter().filter(|l| fft(&l.text)).count(),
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
        let included = self.included(netlist).map(|i| i.files.clone());
        for f in included.unwrap_or_default() {
            self = self.input("a file the netlist includes", f);
        }
        let folders: Vec<PathBuf> = libraries
            .iter()
            .filter_map(|d| fs::canonicalize(d).ok())
            .collect();
        let toml = |p: &Path| p.extension() == Some(OsStr::new("toml"));
        let inside = |p: &PathBuf| toml(p) || folders.iter().any(|d| p.starts_with(d));
        if !folders.is_empty() && replaced.iter().any(inside) {
            for f in cache::library_files(libraries) {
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
