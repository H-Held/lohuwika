// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Waveforms of many runs, written run by run (LoHuWiKa#199): one CSV or binary file with the
//! run number and its values in front of each row, or `-o <dir>/` with one file per run.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

use lohuwika_core::sim::circuit::Table;

use crate::csv::push_g10;
use crate::table_file::{self, Format, ManyRuns, Output};

/// Largest table, in bytes, that its own job turns into text: many small runs format at the
/// same time. Larger ones stay numbers and are formatted while they are written.
const TEXT_BYTES: usize = 1 << 20;

/// Waveform of one run, waiting to be written.
pub(crate) enum Wave {
    /// CSV text with its header.
    Text(Vec<u8>),
    /// Boxed: much larger than the text.
    Rows(Box<Rows>),
    /// A run whose rows are not wanted (`--record on-fail`), with the names of their columns.
    Passed(Vec<String>),
}

/// Rows of a run as numbers.
pub(crate) struct Rows {
    table: Table,
    start: f64,
    options: Output,
}

impl Wave {
    /// `table` from time `start` on; `Err`: it could not be formatted.
    pub(crate) fn new(table: Table, start: f64, options: Output) -> io::Result<Self> {
        let bytes = table.len() * table.columns() * 8;
        if options.format == Format::Csv && bytes <= TEXT_BYTES {
            let mut text = Vec::new();
            table_file::write(&table, start, &options, Some(1), &mut text)?;
            return Ok(Self::Text(text));
        }
        Ok(Self::Rows(Box::new(Rows {
            table,
            start,
            options,
        })))
    }

    /// Bytes in RAM.
    pub(crate) fn bytes(&self) -> u64 {
        match self {
            Self::Text(t) => t.len() as u64,
            Self::Rows(r) => r.table.ram_bytes(),
            Self::Passed(_) => 0,
        }
    }

    fn csv(&self, threads: Option<usize>, out: &mut dyn Write) -> io::Result<()> {
        match self {
            Self::Text(t) => out.write_all(t),
            Self::Rows(r) => {
                table_file::write(&r.table, r.start, &r.options, threads, out).map(|_| ())
            }
            Self::Passed(_) => Ok(()),
        }
    }
}

/// Why a waveform was not written.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Unwritten {
    /// The rows of this run could not be formatted; the others go on.
    Run,
    /// The file cannot be written.
    File(String),
}

/// Where the waveforms go.
enum Target<'a> {
    /// `--record none`.
    Nothing,
    Stdout(&'a mut dyn Write),
    /// `-o <file>`; opened with the first run.
    File(&'a str, Option<File>),
    /// `-o <dir>/`.
    Dir(&'a str),
}

pub(crate) struct Waves<'a> {
    target: Target<'a>,
    format: Format,
    /// `step` or `run`, then the names of its values.
    names: Vec<String>,
    header: bool,
    many: ManyRuns,
    /// Column names of the first run without rows, for a file in which no run has any.
    empty: Option<Vec<String>>,
    /// Whether a run has rows.
    wrote: bool,
    /// Threads that format a large table.
    threads: Option<usize>,
}

/// Whether `-o` names a folder.
pub(crate) fn is_dir(output: &str) -> bool {
    output.ends_with(std::path::is_separator)
}

impl<'a> Waves<'a> {
    /// `output`: `-o`, empty for `out`. A missing folder `-o <dir>/` is made.
    pub(crate) fn new(
        output: &'a str,
        record: bool,
        format: Format,
        names: Vec<String>,
        threads: Option<usize>,
        out: &'a mut dyn Write,
    ) -> Result<Self, Unwritten> {
        let target = if !record {
            Target::Nothing
        } else if output.is_empty() {
            Target::Stdout(out)
        } else if is_dir(output) {
            std::fs::create_dir_all(output).map_err(|_| Unwritten::File(output.to_owned()))?;
            Target::Dir(output)
        } else {
            Target::File(output, None)
        };
        Ok(Self {
            target,
            format,
            names,
            header: true,
            many: ManyRuns::default(),
            empty: None,
            wrote: false,
            threads,
        })
    }

    /// Whether each run gets its own file.
    pub(crate) fn separate(&self) -> bool {
        matches!(self.target, Target::Dir(_))
    }

    /// Write run `k` (from 0) with `values`: its rows, or for a failed run the line with its
    /// error `code` (a binary file: nothing). A run without wanted rows writes nothing.
    pub(crate) fn write(
        &mut self,
        k: usize,
        values: &[f64],
        wave: Result<&Wave, &str>,
    ) -> Result<(), Unwritten> {
        let format = self.format;
        let line = |code: &str| format!("{} {}: error {code}\n", self.names[0], k + 1);
        if let Target::Dir(dir) = self.target {
            let ending = if format == Format::Csv { "csv" } else { "bin" };
            let path = Path::new(dir).join(format!("{}.{ending}", k + 1));
            let written = match (wave, format) {
                (Err(_), Format::Binary) | (Ok(Wave::Passed(_)), _) => {
                    match std::fs::remove_file(&path) {
                        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                        _ => Ok(()),
                    }
                }
                (Err(code), Format::Csv) => std::fs::write(&path, line(code)),
                (Ok(w), _) => File::create(&path).and_then(|mut f| w.csv(self.threads, &mut f)),
            };
            return written.map_err(|_| Unwritten::File(path.to_string_lossy().into_owned()));
        }
        if matches!(self.target, Target::Nothing) || (wave.is_err() && format == Format::Binary) {
            return Ok(());
        }
        if let Ok(Wave::Passed(head)) = wave {
            self.empty.get_or_insert_with(|| head.clone());
            return Ok(());
        }
        self.wrote |= wave.is_ok();
        if let Target::File(path, file @ None) = &mut self.target {
            let open = File::create(*path).map_err(|_| Unwritten::File((*path).to_owned()))?;
            *file = Some(open);
        }
        let mut out = Guarded {
            out: match &mut self.target {
                Target::Stdout(out) => &mut **out,
                Target::File(_, Some(f)) => f,
                _ => return Ok(()),
            },
            failed: false,
        };
        let written = match (wave, format) {
            (Err(code), _) => out.write_all(line(code).as_bytes()),
            (Ok(Wave::Rows(r)), Format::Binary) => {
                let mut front = vec![(k + 1) as f64];
                front.extend_from_slice(values);
                self.many
                    .push(&self.names, &front, &r.table, r.start, &r.options, &mut out)
            }
            (Ok(w), _) => {
                let mut prefix = (k + 1).to_string();
                for v in values {
                    prefix.push(',');
                    push_g10(&mut prefix, *v);
                }
                prefix.push(',');
                let mut rows = Prefixed {
                    head: Some(
                        std::mem::take(&mut self.header).then(|| self.names.join(",") + ","),
                    ),
                    prefix: prefix.into_bytes(),
                    fresh: true,
                    text: Vec::new(),
                    out: &mut out,
                };
                w.csv(self.threads, &mut rows)
            }
        };
        let failed = out.failed;
        match (&self.target, written) {
            (Target::File(path, _), _) if failed => Err(Unwritten::File((*path).to_owned())),
            // As for a single run, a failing standard output is not checked.
            (_, Err(_)) if !failed => Err(Unwritten::Run),
            _ => Ok(()),
        }
    }

    /// The end of a binary file, and the column names when no run has rows.
    pub(crate) fn finish(&mut self) -> Result<(), Unwritten> {
        if let Some(head) = self.empty.take().filter(|_| !self.wrote) {
            let options = Output {
                format: self.format,
                head: Some(head),
                ..Output::default()
            };
            let none = Wave::Rows(Box::new(Rows {
                table: Table::default(),
                start: 0.0,
                options,
            }));
            self.write(0, &vec![0.0; self.names.len() - 1], Ok(&none))?;
        }
        match &mut self.target {
            Target::File(path, Some(file)) => self
                .many
                .finish(file)
                .map_err(|_| Unwritten::File((*path).to_owned())),
            _ => Ok(()),
        }
    }
}

/// Writer that remembers a failure of `out` and goes on: other errors are not of the file.
struct Guarded<'a> {
    out: &'a mut dyn Write,
    failed: bool,
}

impl Write for Guarded<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if !self.failed {
            self.failed = self.out.write_all(buf).is_err();
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.failed {
            self.failed = self.out.flush().is_err();
        }
        Ok(())
    }
}

/// CSV of one run with `prefix` in front of each row. The header line gets the text in `head`
/// in front, or is left out.
struct Prefixed<'a, 'b> {
    /// `Some`: still in the header line.
    head: Option<Option<String>>,
    prefix: Vec<u8>,
    /// At the start of a line.
    fresh: bool,
    text: Vec<u8>,
    out: &'a mut Guarded<'b>,
}

impl Write for Prefixed<'_, '_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.text.clear();
        for line in buf.split_inclusive(|&b| b == b'\n') {
            let end = line.ends_with(b"\n");
            if let Some(head) = &mut self.head {
                if let Some(names) = head {
                    self.text.extend_from_slice(names.as_bytes());
                    names.clear();
                    self.text.extend_from_slice(line);
                }
                if end {
                    self.head = None;
                }
                continue;
            }
            if self.fresh {
                self.text.extend_from_slice(&self.prefix);
            }
            self.text.extend_from_slice(line);
            self.fresh = end;
        }
        self.out.write_all(&self.text)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        vec!["step".to_owned(), "r".to_owned()]
    }

    #[test]
    fn rows_get_the_run_in_front_in_any_pieces() {
        let text = b"time,v(a)\n0,1\n1,2\n";
        for size in 1..text.len() {
            let mut out = Vec::new();
            for head in [Some("step,r,".to_owned()), None] {
                let mut guarded = Guarded {
                    out: &mut out,
                    failed: false,
                };
                let mut p = Prefixed {
                    head: Some(head),
                    prefix: b"3,1000,".to_vec(),
                    fresh: true,
                    text: Vec::new(),
                    out: &mut guarded,
                };
                for piece in text.chunks(size) {
                    p.write_all(piece).expect("memory");
                }
            }
            let rows = "3,1000,0,1\n3,1000,1,2\n";
            let want = format!("step,r,time,v(a)\n{rows}{rows}");
            assert_eq!(String::from_utf8(out).expect("text"), want, "{size}");
        }
    }

    /// Fails after `left` bytes.
    struct Full(usize);

    impl Write for Full {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0 = self
                .0
                .checked_sub(buf.len())
                .ok_or_else(|| io::Error::other("full"))?;
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_failing_standard_output_is_not_checked() {
        let mut out = Full(5);
        let mut w = Waves::new("", true, Format::Csv, names(), None, &mut out).expect("stdout");
        let wave = Wave::Text(b"time,v(a)\n0,1\n".to_vec());
        assert_eq!(w.write(0, &[1e3], Ok(&wave)), Ok(()));
        assert_eq!(w.write(1, &[2e3], Err("E1013")), Ok(()));
    }

    #[test]
    fn a_failed_run_has_its_error_line() {
        let mut out = Vec::new();
        let mut w = Waves::new("", true, Format::Csv, names(), None, &mut out).expect("stdout");
        let wave = Wave::Text(b"time,v(a)\n0,1\n".to_vec());
        assert_eq!(w.write(0, &[1e3], Err("E1013")), Ok(()));
        assert_eq!(w.write(1, &[2e3], Ok(&wave)), Ok(()));
        assert_eq!(
            String::from_utf8(out).expect("text"),
            "step 1: error E1013\nstep,r,time,v(a)\n2,2000,0,1\n"
        );
    }
}
