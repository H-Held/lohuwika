// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! No output of a command replaces one of its inputs or another output (LoHuWiKa#271). Checked
//! before anything is written; no protection against files that change in between.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use lohuwika_spice::netlist::{read_spice_file, take_file_read_time, ReadOptions};

use crate::{cache, fft_cmd, many_file};

/// Links followed from a file that does not exist yet.
const MAX_LINKS: usize = 40;

/// One file, however its path is written.
#[derive(Debug, PartialEq, Eq)]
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

/// Inputs and outputs of one call. Give the outputs first: inputs that cost time to find are
/// looked for only when an output replaces a file.
#[derive(Default)]
pub(crate) struct Files {
    /// What it is, its path.
    inputs: Vec<(&'static str, PathBuf)>,
    /// Its option, its path.
    outputs: Vec<(&'static str, PathBuf)>,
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
        // Only files that name an include are read twice.
        if has(netlist, &[b".inc", b".lib"]) {
            let deck = read_spice_file(netlist, &ReadOptions::default());
            // Not the reading of the run (`--timing`).
            let _ = take_file_read_time();
            for f in deck.files.into_iter().skip(1) {
                self = self.input("a file the netlist includes", f);
            }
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
            for k in 0..count(netlist, b".fft").max(1) {
                self = self.output("--fft-out", fft_cmd::file(out, k));
            }
        }
        self
    }

    /// `-o <file>`, or of `-o <dir>/` the files `<dir>/<run>.<ending>` with the name of a file
    /// given so far.
    pub(crate) fn waveform(mut self, output: &str, ending: &str) -> Self {
        if !many_file::is_dir(output) {
            return self.output("-o", output);
        }
        let of_a_run = |p: &Path| {
            let run = p.file_stem()?.to_str()?.parse::<usize>().ok()?;
            let name = format!("{run}.{ending}");
            (run > 0 && p.file_name()? == OsStr::new(&name)).then_some(name)
        };
        let given = self.inputs.iter().map(|(_, p)| p);
        let mut names: Vec<String> = given
            .chain(self.outputs.iter().map(|(_, p)| p))
            .filter_map(|p| of_a_run(p))
            .collect();
        names.sort();
        names.dedup();
        for n in names {
            self.outputs.push(("-o", Path::new(output).join(n)));
        }
        self
    }

    /// Text of the usage error when an output is an input or another output.
    pub(crate) fn clash(&self) -> Option<String> {
        let mut seen: Vec<(&str, Identity)> = Vec::new();
        for (option, path) in &self.outputs {
            let Some(id) = identity(path) else {
                continue;
            };
            let shown = path.display();
            if let Some((what, _)) = self
                .inputs
                .iter()
                .find(|(_, p)| identity(p).as_ref() == Some(&id))
            {
                return Some(format!("{option}: '{shown}' is {what}"));
            }
            if let Some((other, _)) = seen.iter().find(|(_, i)| *i == id) {
                return Some(format!(
                    "{other} and {option} write the same file '{shown}'"
                ));
            }
            seen.push((option, id));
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
