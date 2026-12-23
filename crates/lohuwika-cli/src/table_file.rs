// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Output of `lohuwika run` from the finished table in memory, as CSV or as a binary file, and
//! `lohuwika convert`, which turns the binary file into the same CSV.
//!
//! Binary files (docs/api/table-file.md), little endian. Version 1: magic `LHWKTAB1`, rows
//! `u64`, columns `u32`, header bytes `u32`, header (UTF-8, the CSV header line without line
//! end, padded with spaces to a multiple of 8), then the rows as `f64`. Version 2
//! (LoHuWiKa#165): magic `LHWKTAB2`, columns `u32`, header bytes `u32`, digits `u32`, bytes
//! `u32` of the key and result text (LoHuWiKa#166, 0 without), header, the text, then packed blocks ([`lohuwika_core::sim::circuit::pack`]) of at most
//! [`BIN_ROWS`] rows, each with rows `u32`, bytes `u32`, FNV-1a 64 of the bytes `u64`; at the
//! end a block of 0 rows whose 8 bytes are the number of all rows.

use std::borrow::Cow;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::mpsc::{sync_channel, Receiver};

use lohuwika_core::sim::circuit::pack::{digits_to_bits, Packer};
use lohuwika_core::sim::circuit::Table;

use crate::cores::allowed_cores;
use crate::csv::{header, write_g10};

/// Version 1: all rows as `f64`.
const MAGIC1: &[u8; 8] = b"LHWKTAB1";
/// Version 2: packed blocks (LoHuWiKa#165).
const MAGIC2: &[u8; 8] = b"LHWKTAB2";

/// Error of a file that is no table file at all.
fn not_a_table() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "not a LoHuWiKa table file")
}

/// Error of a table file that is cut off or whose bytes do not fit together.
fn damaged() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "table file is damaged or incomplete",
    )
}
/// Fixed part before the header text.
const FIXED: usize = 24;
/// Values formatted as one piece, about 200 KiB of text.
const PIECE_VALUES: usize = 1 << 14;
/// Rows of one packed block of a version 2 file.
pub(crate) const BIN_ROWS: usize = 4096;
/// Bytes before the data of a packed block.
const BLOCK_HEAD: usize = 16;
/// Rows that `--thin` keeps back at most before it writes one (bounds its work per row).
const THIN_WINDOW: usize = 1000;
/// Absolute part of the `--thin` tolerance, in V or A.
const THIN_FLOOR: f64 = 1e-6;

/// Unpacked values that a CSV output holds at once, 8 MiB (LoHuWiKa#197).
const PART_VALUES: usize = 1 << 20;

/// File format of `run -o`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Format {
    #[default]
    Csv,
    Binary,
}

impl Format {
    pub(crate) fn parse(s: &str) -> Option<Self> {
        match s {
            "csv" => Some(Self::Csv),
            "bin" => Some(Self::Binary),
            _ => None,
        }
    }
}

/// What `run -o` writes (LoHuWiKa#165).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Output {
    pub format: Format,
    /// `--digits` of a binary file, 6 to 17.
    pub digits: u32,
    /// `--thin`: relative error of the dropped rows.
    pub thin: Option<f64>,
    /// `--save` and `.save`: columns to write, time first; `None`: all.
    pub save: Option<Vec<usize>>,
    /// `--window` (LoHuWiKa#195): first and last time to write.
    pub window: Option<(f64, f64)>,
    /// Column names when the table has its own columns; `None`: from its result.
    pub head: Option<Vec<String>>,
    /// Key and result text of the run (LoHuWiKa#166), version 2 only.
    pub extra: Option<String>,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            format: Format::Csv,
            digits: 17,
            thin: None,
            save: None,
            window: None,
            head: None,
            extra: None,
        }
    }
}

/// Rows written, and before `--thin`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Written {
    pub before: usize,
    pub after: usize,
}

/// Write the rows of `table` from time `start` on.
pub(crate) fn write(
    table: &Table,
    start: f64,
    output: &Output,
    threads: Option<usize>,
    out: &mut dyn Write,
) -> io::Result<Written> {
    let all = table.columns().max(1);
    let (from, end) = output.window.unwrap_or((start, f64::INFINITY));
    let start = start.max(from);
    let full_head = header(&table.result.nodes, &table.result.currents);
    // A table that kept only some columns has them already; else they are chosen here.
    let keep = table
        .kept()
        .is_none()
        .then_some(output.save.as_deref())
        .flatten();
    let named = table.kept().or(keep);
    let (head, columns) = match named {
        _ if output.head.is_some() => {
            let names = output.head.as_deref().unwrap_or_default();
            (format!("{}\n", names.join(",")), names.len())
        }
        Some(named) => {
            let names: Vec<&str> = full_head.trim_end().split(',').collect();
            let picked: Vec<&str> = named
                .iter()
                .filter_map(|&k| names.get(k).copied())
                .collect();
            (format!("{}\n", picked.join(",")), named.len())
        }
        None => (full_head, all),
    };

    let mut thinner = output.thin.map(|e| {
        // Largest magnitude of every written column, for the tolerance.
        let mut top = vec![0.0_f64; columns];
        for b in table.blocks() {
            for r in chosen(inside(b, all, start, end), all, keep).chunks_exact(columns) {
                for (t, v) in top.iter_mut().zip(r) {
                    if v.is_finite() {
                        *t = t.max(v.abs());
                    }
                }
            }
        }
        // Absolute floor 1e-6 (V or A), as documented (LoHuWiKa#185).
        Thinner::new(top.iter().map(|t| e * t + THIN_FLOOR).collect())
    });
    let mut sink: Box<dyn Sink<'_> + '_> = match output.format {
        Format::Csv => {
            out.write_all(head.as_bytes())?;
            Box::new(CsvSink {
                columns,
                threads,
                batch: Vec::new(),
                owned: 0,
                out,
            })
        }
        Format::Binary => {
            write_head(head.trim_end(), columns, output, out)?;
            Box::new(BinSink {
                pack: Packing::new(columns, output.digits),
                out,
            })
        }
    };
    let mut written = Written::default();
    for b in table.blocks() {
        let b = chosen(inside(b, all, start, end), all, keep);
        written.before += b.len() / columns;
        let b = match &mut thinner {
            None => b,
            Some(t) => Cow::Owned(t.rows(&b, columns)),
        };
        written.after += b.len() / columns;
        sink.take(b)?;
    }
    if let Some(t) = &mut thinner {
        let last = t.finish();
        written.after += last.len() / columns;
        sink.take(Cow::Owned(last))?;
    }
    sink.finish()?;
    Ok(written)
}

/// Start of a version 2 file, up to the first block.
fn write_head(head: &str, columns: usize, output: &Output, out: &mut dyn Write) -> io::Result<()> {
    let mut text = head.to_owned();
    while text.len() % 8 != 0 {
        text.push(' ');
    }
    out.write_all(MAGIC2)?;
    out.write_all(&(columns as u32).to_le_bytes())?;
    out.write_all(&(text.len() as u32).to_le_bytes())?;
    let mut extra = Vec::new();
    if let Some(e) = &output.extra {
        let mut e = e.clone().into_bytes();
        while e.len() % 8 != 0 {
            e.push(b' ');
        }
        extra.extend(fnv(&e).to_le_bytes());
        extra.extend(e);
    }
    out.write_all(&output.digits.to_le_bytes())?;
    out.write_all(&(extra.len() as u32).to_le_bytes())?;
    out.write_all(text.as_bytes())?;
    out.write_all(&extra)
}

/// One binary file with the rows of many runs, written run by run (LoHuWiKa#195, #199).
#[derive(Default)]
pub(crate) struct ManyRuns {
    pack: Option<Packing>,
}

impl ManyRuns {
    /// Append the rows of one run that [`write`] would write, each with `values` in front;
    /// `names` are the names of `values`.
    pub(crate) fn push(
        &mut self,
        names: &[String],
        values: &[f64],
        table: &Table,
        start: f64,
        output: &Output,
        out: &mut dyn Write,
    ) -> io::Result<()> {
        let (from, end) = output.window.unwrap_or((start, f64::INFINITY));
        let all = table.columns().max(1);
        let head = part_head(table, output);
        if self.pack.is_none() {
            let names: Vec<&str> = names.iter().chain(&head).map(String::as_str).collect();
            write_head(&names.join(","), names.len(), &Output::default(), out)?;
            self.pack = Some(Packing::new(names.len(), Output::default().digits));
        }
        let pack = self.pack.get_or_insert_with(Packing::default);
        let keep = table.kept().is_none().then_some(output.save.as_deref());
        for b in table.blocks() {
            let rows = chosen(inside(b, all, start.max(from), end), all, keep.flatten());
            for row in rows.chunks_exact(head.len()) {
                pack.rows.extend_from_slice(values);
                pack.rows.extend_from_slice(row);
                pack.full(out)?;
            }
        }
        Ok(())
    }

    /// Write the end of the file; nothing when no run was written.
    pub(crate) fn finish(&mut self, out: &mut dyn Write) -> io::Result<()> {
        self.pack.take().map_or(Ok(()), |mut p| p.finish(out))
    }
}

/// Names of the columns that [`write`] would write.
fn part_head(table: &Table, output: &Output) -> Vec<String> {
    let named = table.kept().or(output.save.as_deref());
    output.head.clone().unwrap_or_else(|| {
        let full = header(&table.result.nodes, &table.result.currents);
        let names: Vec<&str> = full.trim_end().split(',').collect();
        match named {
            Some(named) => named.iter().map(|&k| names[k].to_owned()).collect(),
            None => names.into_iter().map(str::to_owned).collect(),
        }
    })
}

/// Rows from time `start` to `end`: the times ascend, so whole blocks and the beginning and
/// the end of one block are left out.
fn inside(b: Cow<'_, [f64]>, all: usize, start: f64, end: f64) -> Cow<'_, [f64]> {
    let early = b.chunks_exact(all).take_while(|r| r[0] < start).count();
    let late = b.chunks_exact(all).rev().take_while(|r| r[0] > end).count();
    let (first, last) = (early * all, (b.len() - late * all).max(early * all));
    match b {
        Cow::Borrowed(s) => Cow::Borrowed(&s[first..last]),
        Cow::Owned(mut v) => {
            v.truncate(last);
            v.drain(..first);
            Cow::Owned(v)
        }
    }
}

/// Only the columns `keep` of rows with `all` values.
fn chosen<'t>(b: Cow<'t, [f64]>, all: usize, keep: Option<&[usize]>) -> Cow<'t, [f64]> {
    match keep {
        None => b,
        Some(keep) => Cow::Owned(
            b.chunks_exact(all)
                .flat_map(|r| keep.iter().map(move |&k| r[k]))
                .collect(),
        ),
    }
}

/// Receiver of the written rows.
trait Sink<'t> {
    fn take(&mut self, rows: Cow<'t, [f64]>) -> io::Result<()>;
    fn finish(&mut self) -> io::Result<()>;
}

/// CSV: rows of borrowed blocks are formatted at the end in one go, as before LoHuWiKa#165;
/// own rows (unpacked, chosen columns, thinned) at about 64 MiB.
struct CsvSink<'t, 'w> {
    columns: usize,
    threads: Option<usize>,
    batch: Vec<Cow<'t, [f64]>>,
    owned: usize,
    out: &'w mut dyn Write,
}

impl CsvSink<'_, '_> {
    fn flush_batch(&mut self) -> io::Result<()> {
        let parts: Vec<&[f64]> = self.batch.iter().map(|b| &b[..]).collect();
        write_csv_rows(&parts, self.columns, self.threads, self.out)?;
        self.batch.clear();
        self.owned = 0;
        Ok(())
    }
}

impl<'t> Sink<'t> for CsvSink<'t, '_> {
    fn take(&mut self, rows: Cow<'t, [f64]>) -> io::Result<()> {
        // Only own rows count: the plain case (all in RAM, nothing chosen) stays one call as
        // before LoHuWiKa#165.
        if let Cow::Owned(v) = &rows {
            self.owned += v.len();
        }
        if !rows.is_empty() {
            self.batch.push(rows);
        }
        if self.owned >= PART_VALUES {
            self.flush_batch()?;
        }
        Ok(())
    }

    fn finish(&mut self) -> io::Result<()> {
        self.flush_batch()?;
        self.out.flush()
    }
}

/// Version 2 binary file.
struct BinSink<'w> {
    pack: Packing,
    out: &'w mut dyn Write,
}

impl<'t> Sink<'t> for BinSink<'_> {
    fn take(&mut self, rows: Cow<'t, [f64]>) -> io::Result<()> {
        self.pack.rows.extend_from_slice(&rows);
        self.pack.full(self.out)
    }

    fn finish(&mut self) -> io::Result<()> {
        self.pack.finish(self.out)
    }
}

/// Packed blocks of [`BIN_ROWS`] rows.
#[derive(Default)]
struct Packing {
    columns: usize,
    bits: u32,
    rows: Vec<f64>,
    total: u64,
    packer: Packer,
    bytes: Vec<u8>,
}

impl Packing {
    fn new(columns: usize, digits: u32) -> Self {
        Self {
            columns,
            bits: digits_to_bits(digits),
            ..Self::default()
        }
    }

    fn block(&mut self, values: usize, out: &mut dyn Write) -> io::Result<()> {
        let n = values / self.columns;
        self.bytes.clear();
        self.packer.pack(
            &self.rows[..values],
            self.columns,
            self.bits,
            &mut self.bytes,
        );
        write_block(out, n as u32, &self.bytes)?;
        self.rows.drain(..values);
        self.total += n as u64;
        Ok(())
    }

    /// Write the full blocks.
    fn full(&mut self, out: &mut dyn Write) -> io::Result<()> {
        let full = BIN_ROWS * self.columns;
        while self.rows.len() >= full {
            self.block(full, out)?;
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut dyn Write) -> io::Result<()> {
        if !self.rows.is_empty() {
            self.block(self.rows.len(), out)?;
        }
        write_block(out, 0, &self.total.to_le_bytes())?;
        out.flush()
    }
}

fn write_block(out: &mut dyn Write, rows: u32, bytes: &[u8]) -> io::Result<()> {
    out.write_all(&rows.to_le_bytes())?;
    out.write_all(&(bytes.len() as u32).to_le_bytes())?;
    out.write_all(&fnv(bytes).to_le_bytes())?;
    out.write_all(bytes)
}

/// FNV-1a, 64 bits.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// `--thin` (LoHuWiKa#165): a row is dropped when the straight line between the last written
/// row and a later one misses none of the dropped rows by more than the tolerance of a
/// column. First and last row stay; peaks and edges stay because they miss the line.
struct Thinner {
    tol: Vec<f64>,
    anchor: Option<Vec<f64>>,
    pending: Vec<f64>,
}

impl Thinner {
    fn new(tol: Vec<f64>) -> Self {
        Self {
            tol,
            anchor: None,
            pending: Vec::new(),
        }
    }

    /// Whether the line from the anchor to `r` covers every pending row.
    fn covers(&self, a: &[f64], r: &[f64], columns: usize) -> bool {
        let span = r[0] - a[0];
        if span.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return false;
        }
        self.pending.chunks_exact(columns).all(|p| {
            let f = (p[0] - a[0]) / span;
            (1..columns).all(|j| {
                let line = a[j] + (r[j] - a[j]) * f;
                (p[j] - line).abs() <= self.tol[j]
            })
        })
    }

    /// The rows to write so far out of `rows`.
    fn rows(&mut self, rows: &[f64], columns: usize) -> Vec<f64> {
        let mut kept = Vec::new();
        for r in rows.chunks_exact(columns) {
            // Taken out and put back: no copy of the anchor per row.
            let Some(mut a) = self.anchor.take() else {
                kept.extend_from_slice(r);
                self.anchor = Some(r.to_vec());
                continue;
            };
            let waiting = self.pending.len() / columns;
            if waiting == 0 || (waiting < THIN_WINDOW && self.covers(&a, r, columns)) {
                self.pending.extend_from_slice(r);
                self.anchor = Some(a);
                continue;
            }
            // The last pending row is kept; the ones before it lie on the line to it.
            a.copy_from_slice(&self.pending[self.pending.len() - columns..]);
            kept.extend_from_slice(&a);
            self.anchor = Some(a);
            self.pending.clear();
            self.pending.extend_from_slice(r);
        }
        kept
    }

    /// The last row.
    fn finish(&mut self) -> Vec<f64> {
        let columns = self.tol.len();
        if self.pending.len() >= columns {
            self.pending.split_off(self.pending.len() - columns)
        } else {
            Vec::new()
        }
    }
}

/// Rows as CSV text. Thread `k` of `n` formats the pieces `k, k + n, ...`; the caller writes
/// them in order. The text does not depend on the number of threads.
fn write_csv_rows(
    blocks: &[&[f64]],
    columns: usize,
    threads: Option<usize>,
    out: &mut dyn Write,
) -> io::Result<()> {
    let size = (PIECE_VALUES / columns).max(1) * columns;
    let pieces: Vec<&[f64]> = blocks.iter().flat_map(|b| b.chunks(size)).collect();
    let allowed = allowed_cores();
    let threads = threads
        .map_or(allowed, |n| n.min(allowed))
        .min(pieces.len());
    if threads <= 1 {
        let mut text = Vec::new();
        for p in &pieces {
            format_rows(p, columns, &mut text);
            out.write_all(&text)?;
        }
        return out.flush();
    }
    std::thread::scope(|scope| {
        let texts: Vec<Receiver<Vec<u8>>> = (0..threads)
            .map(|k| {
                // Two finished pieces may wait per thread: bounds the memory.
                let (tx, rx) = sync_channel(2);
                let own = pieces.iter().skip(k).step_by(threads);
                scope.spawn(move || {
                    for p in own {
                        let mut text = Vec::new();
                        format_rows(p, columns, &mut text);
                        // The receiver is gone after a write error.
                        if tx.send(text).is_err() {
                            return;
                        }
                    }
                });
                rx
            })
            .collect();
        for k in 0..pieces.len() {
            let text = texts[k % threads]
                .recv()
                .map_err(|_| io::Error::other("CSV formatting thread failed"))?;
            out.write_all(&text)?;
        }
        out.flush()
    })
}

fn format_rows(rows: &[f64], columns: usize, text: &mut Vec<u8>) {
    text.clear();
    text.reserve(rows.len() * 14);
    for row in rows.chunks_exact(columns) {
        for (i, v) in row.iter().enumerate() {
            if i > 0 {
                text.push(b',');
            }
            write_g10(text, *v);
        }
        text.push(b'\n');
    }
}

/// An opened version 1 table: the head is read and the length of the file fits it.
pub(crate) struct Stored<R> {
    input: R,
    header: String,
    columns: usize,
    values: usize,
}

impl<R: Read> Stored<R> {
    /// Check the head of a table file of `length` bytes.
    ///
    /// # Errors
    /// `InvalidData` with a message for a file that is no complete table, else the error of the
    /// reader.
    pub(crate) fn open(mut input: R, length: u64) -> io::Result<Self> {
        let mut fixed = [0; FIXED];
        if length < FIXED as u64 {
            return Err(not_a_table());
        }
        input.read_exact(&mut fixed)?;
        if &fixed[..8] != MAGIC1 {
            return Err(not_a_table());
        }
        let word = |at: usize, n: usize| {
            let mut w = [0; 8];
            w[..n].copy_from_slice(&fixed[at..at + n]);
            u64::from_le_bytes(w)
        };
        let (rows, columns, head) = (word(8, 8), word(16, 4), word(20, 4));
        let values = rows.checked_mul(columns);
        let size = values
            .and_then(|n| n.checked_mul(8))
            .and_then(|n| n.checked_add(FIXED as u64 + head));
        if columns == 0 || size != Some(length) {
            return Err(damaged());
        }
        let mut header = vec![0; head as usize];
        input.read_exact(&mut header)?;
        let header = String::from_utf8(header).map_err(|_| damaged())?;
        Ok(Self {
            input,
            header,
            columns: columns as usize,
            values: values.and_then(|n| n.try_into().ok()).ok_or_else(damaged)?,
        })
    }

    /// Write the CSV `run` would have written. Holds one part of the table at a time.
    pub(crate) fn write_csv(
        mut self,
        threads: Option<usize>,
        out: &mut dyn Write,
    ) -> io::Result<()> {
        writeln!(out, "{}", self.header.trim_end())?;
        let part = (PART_VALUES / self.columns).max(1) * self.columns;
        let mut bytes = Vec::new();
        let mut rows: Vec<f64> = Vec::new();
        while self.values > 0 {
            let n = part.min(self.values);
            self.values -= n;
            bytes.resize(8 * n, 0);
            self.input.read_exact(&mut bytes)?;
            let value =
                |b: &[u8]| f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
            rows.clear();
            rows.extend(bytes.chunks_exact(8).map(value));
            write_csv_rows(&[&rows], self.columns, threads, out)?;
        }
        out.flush()
    }
}

/// An opened version 2 table (LoHuWiKa#165). [`Packed::open`] checked every block once;
/// [`Packed::open_head`] only the head, then [`Packed::rows`] checks the blocks (LoHuWiKa#191).
pub(crate) struct Packed<R> {
    input: R,
    header: String,
    /// Key and result text (LoHuWiKa#166).
    extra: Option<String>,
    columns: usize,
    bits: u32,
    /// Offset of the first block.
    first: u64,
    /// Bytes of the file.
    length: u64,
}

impl<R: Read + Seek> Packed<R> {
    /// Check a version 2 file of `length` bytes from its start: head, every block (length,
    /// checksum, rows) and the end block.
    ///
    /// # Errors
    /// `InvalidData` with a message for a file that is no complete table, else the error of the
    /// reader.
    pub(crate) fn open(input: R, length: u64) -> io::Result<Self> {
        let mut table = Self::open_head(input, length)?;
        let mut blocks = table.blocks(true)?;
        while blocks.skip()? {}
        table.input.seek(SeekFrom::Start(table.first))?;
        Ok(table)
    }

    /// Check only the head of a version 2 file of `length` bytes: fixed part, header, key and
    /// result text with its checksum (LoHuWiKa#191). The blocks are checked by [`Packed::rows`].
    ///
    /// # Errors
    /// As [`Packed::open`], for the head only.
    pub(crate) fn open_head(mut input: R, length: u64) -> io::Result<Self> {
        let mut fixed = [0; FIXED];
        if length < FIXED as u64 {
            return Err(damaged());
        }
        input.read_exact(&mut fixed)?;
        if &fixed[..8] != MAGIC2 {
            return Err(not_a_table());
        }
        let word = |at: usize| {
            u32::from_le_bytes([fixed[at], fixed[at + 1], fixed[at + 2], fixed[at + 3]])
        };
        let (columns, head, digits) = (word(8) as usize, u64::from(word(12)), word(16));
        let extra_len = u64::from(word(20));
        if columns == 0
            || !(6..=17).contains(&digits)
            || FIXED as u64 + head + extra_len > length
            || extra_len % 8 != 0
            || extra_len == 8
        {
            return Err(damaged());
        }
        let mut header = vec![0; head as usize];
        input.read_exact(&mut header)?;
        let header = String::from_utf8(header).map_err(|_| damaged())?;
        let mut extra = None;
        if extra_len > 0 {
            let mut raw = vec![0; extra_len as usize];
            input.read_exact(&mut raw)?;
            let sum = u64::from_le_bytes(raw[..8].try_into().map_err(|_| damaged())?);
            if fnv(&raw[8..]) != sum {
                return Err(damaged());
            }
            let text = String::from_utf8(raw.split_off(8)).map_err(|_| damaged())?;
            extra = Some(text.trim_end_matches(' ').to_owned());
        }
        Ok(Self {
            input,
            header,
            extra,
            columns,
            bits: digits_to_bits(digits),
            first: FIXED as u64 + head + extra_len,
            length,
        })
    }

    /// Write the CSV `run` would have written. Holds a few blocks at a time.
    pub(crate) fn write_csv(
        mut self,
        threads: Option<usize>,
        out: &mut dyn Write,
    ) -> io::Result<()> {
        writeln!(out, "{}", self.header.trim_end())?;
        let columns = self.columns;
        // Checked by `open`.
        let mut blocks = self.blocks(false)?;
        let mut rows = Vec::new();
        loop {
            let more = blocks.next(&mut rows)?;
            if !more || rows.len() >= PART_VALUES {
                write_csv_rows(&[&rows], columns, threads, out)?;
                rows.clear();
            }
            if !more {
                return out.flush();
            }
        }
    }

    /// Every row in order to `row` (LoHuWiKa#166), checking every block and the end block as
    /// [`Packed::open`] does, in the same pass (LoHuWiKa#191). Rows of a block are given only
    /// after its check; rows before a damaged block are given.
    ///
    /// `keep`: only these columns, ascending (`None`: all); the check still covers every byte.
    /// `threads` blocks are checked and unpacked at a time (LoHuWiKa#226).
    ///
    /// # Errors
    /// The error of the reader, or `InvalidData` for a damaged block or end block.
    pub(crate) fn rows(
        mut self,
        keep: Option<&[usize]>,
        threads: usize,
        row: &mut dyn FnMut(&[f64]),
    ) -> io::Result<()> {
        let (columns, bits) = (self.columns, self.bits);
        let width = keep.map_or(columns, <[usize]>::len).max(1);
        let mut parts: Vec<Part> = Vec::new();
        parts.resize_with(threads.max(1), Part::default);
        let mut blocks = self.blocks(true)?;
        loop {
            let mut count = 0;
            let mut end = None;
            while count < parts.len() && end.is_none() {
                let part = &mut parts[count];
                match blocks.fetch(&mut part.bytes) {
                    Ok(Some((rows, sum))) => {
                        (part.rows, part.sum) = (rows, sum);
                        count += 1;
                    }
                    Ok(None) => end = Some(Ok(())),
                    Err(e) => end = Some(Err(e)),
                }
            }
            let parts = &mut parts[..count];
            std::thread::scope(|s| {
                let mut own = None;
                for part in parts.iter_mut() {
                    if own.is_none() {
                        own = Some(part);
                    } else {
                        s.spawn(move || part.unpack(columns, bits, keep));
                    }
                }
                if let Some(part) = own {
                    part.unpack(columns, bits, keep);
                }
            });
            for part in parts {
                if !part.good {
                    return Err(damaged());
                }
                part.values.chunks_exact(width).for_each(&mut *row);
            }
            if let Some(end) = end {
                return end;
            }
        }
    }

    /// The blocks from the first one on; `check`: compare checksums and the end block.
    fn blocks(&mut self, check: bool) -> io::Result<Blocks<'_, R>> {
        self.input.seek(SeekFrom::Start(self.first))?;
        Ok(Blocks {
            input: &mut self.input,
            columns: self.columns,
            bits: self.bits,
            packer: Packer::default(),
            bytes: Vec::new(),
            at: self.first,
            length: self.length,
            rows: 0,
            check,
        })
    }

    /// Columns per row.
    pub(crate) fn columns(&self) -> usize {
        self.columns
    }

    /// Whether the file keeps all bits of the values (`--digits 17`).
    pub(crate) fn all_bits(&self) -> bool {
        self.bits >= lohuwika_core::sim::circuit::pack::ALL_BITS
    }
}

/// One block on its way through [`Packed::rows`].
#[derive(Default)]
struct Part {
    bytes: Vec<u8>,
    rows: usize,
    /// Checksum in the file.
    sum: u64,
    packer: Packer,
    values: Vec<f64>,
    /// The checksum fits and the rows are in `values`.
    good: bool,
}

impl Part {
    fn unpack(&mut self, columns: usize, bits: u32, keep: Option<&[usize]>) {
        self.values.clear();
        self.good = fnv(&self.bytes) == self.sum
            && self
                .packer
                .unpack_columns(
                    &self.bytes,
                    self.rows,
                    columns,
                    bits,
                    keep,
                    &mut self.values,
                )
                .is_some();
    }
}

/// Reader of the packed blocks of a [`Packed`] table, one after the other.
struct Blocks<'a, R> {
    input: &'a mut R,
    columns: usize,
    bits: u32,
    packer: Packer,
    bytes: Vec<u8>,
    /// Offset of the next block.
    at: u64,
    length: u64,
    /// Rows of the blocks read so far.
    rows: u64,
    /// Compare checksums and the end block.
    check: bool,
}

impl<R: Read> Blocks<'_, R> {
    /// Read the next block into `bytes`: its rows and the checksum it must have; `None` at the
    /// end block, which is checked here.
    fn fetch(&mut self, bytes: &mut Vec<u8>) -> io::Result<Option<(usize, u64)>> {
        let (n, size, sum) =
            read_block_head(self.input, self.at, self.length).ok_or_else(damaged)?;
        self.at += (BLOCK_HEAD + size) as u64;
        bytes.resize(size, 0);
        self.input.read_exact(bytes)?;
        if n == 0 {
            let total = <[u8; 8]>::try_from(&bytes[..]).map_err(|_| damaged())?;
            let good = fnv(bytes) == sum
                && u64::from_le_bytes(total) == self.rows
                && self.at == self.length;
            if self.check && !good {
                return Err(damaged());
            }
            return Ok(None);
        }
        self.rows += u64::from(n);
        Ok(Some((n as usize, sum)))
    }

    /// Read the next block into `self.bytes`; its rows, `None` at the end block.
    fn read(&mut self) -> io::Result<Option<usize>> {
        let mut bytes = std::mem::take(&mut self.bytes);
        let head = self.fetch(&mut bytes);
        self.bytes = bytes;
        match head? {
            Some((_, sum)) if self.check && fnv(&self.bytes) != sum => Err(damaged()),
            head => Ok(head.map(|(rows, _)| rows)),
        }
    }

    /// Check the next block without unpacking it; `false` at the end block.
    fn skip(&mut self) -> io::Result<bool> {
        Ok(self.read()?.is_some())
    }

    /// Append the rows of the next block to `values`; `false` at the end block.
    fn next(&mut self, values: &mut Vec<f64>) -> io::Result<bool> {
        let Some(n) = self.read()? else {
            return Ok(false);
        };
        self.packer
            .unpack(&self.bytes, n, self.columns, self.bits, values)
            .ok_or_else(damaged)?;
        Ok(true)
    }
}

/// Rows, bytes and checksum of the block at `at`; `None` when it does not fit into the file.
fn read_block_head<R: Read>(input: &mut R, at: u64, length: u64) -> Option<(u32, usize, u64)> {
    if at + BLOCK_HEAD as u64 > length {
        return None;
    }
    let mut head = [0; BLOCK_HEAD];
    input.read_exact(&mut head).ok()?;
    let n = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
    let sum = u64::from_le_bytes(head[8..].try_into().ok()?);
    if at + (BLOCK_HEAD as u64) + u64::from(size) > length || (n == 0 && size != 8) {
        return None;
    }
    Some((n, size as usize, sum))
}

/// The first 8 bytes of `input`, if it has 8; `input` is back at its start.
fn magic<R: Read + Seek>(input: &mut R) -> io::Result<Option<[u8; 8]>> {
    let mut magic = [0; 8];
    let n = input.read(&mut magic)?;
    input.seek(SeekFrom::Start(0))?;
    Ok((n == 8).then_some(magic))
}

/// A table file of either version.
pub(crate) enum AnyTable<R> {
    V1(Stored<R>),
    V2(Packed<R>),
}

impl<R: Read + Seek> AnyTable<R> {
    /// Open a table file of `length` bytes by its magic.
    ///
    /// # Errors
    /// As [`Stored::open`] and [`Packed::open`].
    pub(crate) fn open(input: R, length: u64) -> io::Result<Self> {
        Self::by_magic(input, length, Packed::open)
    }

    /// Open a table file of `length` bytes by its magic; a version 2 file with
    /// [`Packed::open_head`] (LoHuWiKa#191).
    ///
    /// # Errors
    /// As [`Stored::open`] and [`Packed::open_head`].
    pub(crate) fn open_head(input: R, length: u64) -> io::Result<Self> {
        Self::by_magic(input, length, Packed::open_head)
    }

    /// A version 2 file by its magic opened with `v2`, else a version 1 file.
    fn by_magic(
        mut input: R,
        length: u64,
        v2: fn(R, u64) -> io::Result<Packed<R>>,
    ) -> io::Result<Self> {
        if magic(&mut input)? == Some(*MAGIC2) {
            return v2(input, length).map(Self::V2);
        }
        Stored::open(input, length).map(Self::V1)
    }

    /// Key and result text of a version 2 file written by `run` (LoHuWiKa#166).
    pub(crate) fn extra(&self) -> Option<&str> {
        match self {
            Self::V1(_) => None,
            Self::V2(t) => t.extra.as_deref(),
        }
    }

    pub(crate) fn write_csv(self, threads: Option<usize>, out: &mut dyn Write) -> io::Result<()> {
        match self {
            Self::V1(t) => t.write_csv(threads, out),
            Self::V2(t) => t.write_csv(threads, out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::csv::format_g10;

    // Test inputs only: both sides get the same value (LoHuWiKa#009 R3).
    #[allow(clippy::disallowed_methods)]
    fn values(rows: usize) -> Vec<f64> {
        (0..rows)
            .flat_map(|i| [i as f64 * 1e-6, (i as f64 * 0.1).sin(), -(i as f64) * 1e-9])
            .collect()
    }

    // TC-162-1: replaces `streamed_text_does_not_depend_on_threads` of `csv.rs`, removed
    // with `stream_rows`.
    #[test]
    fn text_does_not_depend_on_threads_or_blocks() {
        let v = values(50_000);
        let mut want = String::new();
        for r in v.chunks(3) {
            let cells: Vec<String> = r.iter().map(|&v| format_g10(v)).collect();
            want.push_str(&cells.join(","));
            want.push('\n');
        }
        for threads in [Some(1), Some(2), Some(3), Some(12), None] {
            for cut in [0, 3, 60_000] {
                let mut out = Vec::new();
                write_csv_rows(&[&v[..cut], &v[cut..]], 3, threads, &mut out).expect("memory");
                assert!(out == want.as_bytes(), "{threads:?} {cut}");
            }
        }
    }

    // TC-162-1: replaces the test of the same name in `csv.rs`, removed with `stream_rows`.
    #[test]
    fn write_error_is_returned_without_hanging() {
        struct Full(usize);
        impl Write for Full {
            fn write(&mut self, b: &[u8]) -> io::Result<usize> {
                self.0 += 1;
                if self.0 > 2 {
                    return Err(io::Error::other("disk full"));
                }
                Ok(b.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let v = values(200_000);
        for threads in [Some(1), Some(2)] {
            let e = write_csv_rows(&[&v], 3, threads, &mut Full(0)).expect_err("write error");
            assert_eq!(e.to_string(), "disk full");
        }
    }

    #[test]
    fn damaged_table_files_are_refused() {
        let mut good = Vec::new();
        good.extend(MAGIC1);
        good.extend(1_u64.to_le_bytes());
        good.extend(2_u32.to_le_bytes());
        good.extend(16_u32.to_le_bytes());
        good.extend(b"time,v(out)     ");
        good.extend([0.5_f64, 1.25].iter().flat_map(|v| v.to_le_bytes()));
        let run = |b: &[u8]| {
            let mut out = Vec::new();
            Stored::open(b, b.len() as u64)
                .and_then(|t| t.write_csv(None, &mut out))
                .map(|()| String::from_utf8(out).expect("UTF-8"))
                .map_err(|e| e.to_string())
        };
        assert_eq!(run(&good).as_deref(), Ok("time,v(out)\n0.5,1.25\n"));
        let damaged = "table file is damaged or incomplete";
        assert_eq!(run(&good[..good.len() - 1]).expect_err("refused"), damaged);
        let mut huge = good.clone();
        huge[8..16].fill(0xff);
        assert_eq!(run(&huge).expect_err("refused"), damaged);
        let mut no_columns = good.clone();
        no_columns[16] = 0;
        assert_eq!(run(&no_columns).expect_err("refused"), damaged);
        assert_eq!(
            run(b"time,v(out)\n").expect_err("refused"),
            "not a LoHuWiKa table file"
        );
        assert_eq!(run(b"").expect_err("refused"), "not a LoHuWiKa table file");
    }

    /// A table of `rows` rows: time, two voltages with a peak at row 500, one current.
    // Test inputs only: both sides get the same value (LoHuWiKa#009 R3).
    #[allow(clippy::disallowed_methods)]
    fn table(rows: usize) -> Table {
        use lohuwika_core::sim::circuit::{Sample, SimResult};
        let samples = (0..rows)
            .map(|i| {
                let t = i as f64 * 1e-6;
                let peak = if i == 500 { 3.0 } else { 0.0 };
                Sample {
                    time: t,
                    volts: vec![0.0, (t * 1e3).sin(), t * 2e3 + peak],
                    amps: vec![-0.0],
                }
            })
            .collect();
        let r = SimResult {
            nodes: vec!["0".into(), "a".into(), "b".into()],
            currents: vec!["i(v1)".into()],
            samples,
            ..SimResult::default()
        };
        Table::from_samples(&r)
    }

    fn written(t: &Table, o: &Output) -> (Vec<u8>, Written) {
        let mut out = Vec::new();
        let w = write(t, 0.0, o, Some(2), &mut out).expect("memory");
        (out, w)
    }

    fn converted(bin: &[u8]) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        AnyTable::open(io::Cursor::new(bin), bin.len() as u64)?.write_csv(Some(2), &mut out)?;
        Ok(out)
    }

    #[test]
    fn packed_file_gives_the_same_csv() {
        let t = table(10_000);
        let (csv, w) = written(&t, &Output::default());
        assert_eq!((w.before, w.after), (10_000, 10_000));
        let bin = Output {
            format: Format::Binary,
            ..Output::default()
        };
        let (packed, _) = written(&t, &bin);
        assert_eq!(&packed[..8], MAGIC2);
        assert!(packed.len() < 10_000 * 4 * 8 / 2, "{}", packed.len());
        assert!(converted(&packed).expect("valid") == csv);
    }

    #[test]
    fn damaged_packed_files_are_refused() {
        let bin = Output {
            format: Format::Binary,
            ..Output::default()
        };
        let (packed, _) = written(&table(5000), &bin);
        let damaged = "table file is damaged or incomplete";
        let cut = converted(&packed[..packed.len() - 1]).expect_err("cut");
        assert_eq!(cut.to_string(), damaged);
        // Every byte of the first block head and one inside its data.
        let first = FIXED + u32::from_le_bytes(packed[12..16].try_into().expect("4")) as usize;
        for at in (first..first + BLOCK_HEAD).chain([first + BLOCK_HEAD + 100]) {
            let mut b = packed.clone();
            b[at] ^= 0x10;
            let e = converted(&b).expect_err("changed byte");
            assert_eq!(e.to_string(), damaged, "byte {at}");
        }
    }

    /// All rows of a packed file through `open_head` and `rows` (LoHuWiKa#191).
    fn rows_after_head(bin: &[u8]) -> io::Result<Vec<f64>> {
        let AnyTable::V2(t) = AnyTable::open_head(io::Cursor::new(bin), bin.len() as u64)? else {
            panic!("version 2 expected");
        };
        let mut values = Vec::new();
        t.rows(None, 1, &mut |r| values.extend_from_slice(r))?;
        Ok(values)
    }

    /// LoHuWiKa#226: any number of threads and any choice of columns give the values of one
    /// thread; a damaged block is found also when none of its columns is chosen, after the rows
    /// of the blocks before it.
    #[test]
    fn rows_do_not_depend_on_threads_and_choice() {
        let t = table(5 * BIN_ROWS + 7);
        let (packed, _) = written(
            &t,
            &Output {
                format: Format::Binary,
                ..Output::default()
            },
        );
        let read = |bin: &[u8], keep: Option<&[usize]>, threads: usize| {
            let AnyTable::V2(t) =
                AnyTable::open_head(io::Cursor::new(bin), bin.len() as u64).expect("head")
            else {
                panic!("version 2 expected");
            };
            let mut values = Vec::new();
            let end = t.rows(keep, threads, &mut |r| {
                values.extend(r.iter().map(|v| v.to_bits()));
            });
            (values, end.map_err(|e| e.to_string()))
        };
        let (all, end) = read(&packed, None, 1);
        assert_eq!(end, Ok(()));
        assert_eq!(all.len(), 4 * (5 * BIN_ROWS + 7));
        // Last byte before the end block: last column of the last block.
        let mut bad = packed.clone();
        let at = bad.len() - BLOCK_HEAD - 8 - 1;
        bad[at] ^= 1;
        for threads in [1, 2, 3, 6, 7, 40] {
            for keep in [None, Some(&[0, 2][..]), Some(&[0])] {
                let columns = keep.unwrap_or(&[0, 1, 2, 3]);
                let want: Vec<u64> = all
                    .chunks(4)
                    .flat_map(|r| columns.iter().map(|&j| r[j]))
                    .collect();
                assert!(read(&packed, keep, threads) == (want.clone(), Ok(())));
                let (rows, end) = read(&bad, keep, threads);
                assert_eq!(end, Err("table file is damaged or incomplete".to_owned()));
                assert!(rows == want[..5 * BIN_ROWS * columns.len()]);
            }
        }
    }

    #[test]
    fn rows_after_the_head_give_every_value() {
        let t = table(10_000);
        let bin = Output {
            format: Format::Binary,
            extra: Some("key".to_owned()),
            ..Output::default()
        };
        let (packed, _) = written(&t, &bin);
        let all: Vec<f64> = t.rows().flat_map(|r| r.into_owned()).collect();
        let values = rows_after_head(&packed).expect("valid");
        assert!(values
            .iter()
            .map(|v| v.to_bits())
            .eq(all.iter().map(|v| v.to_bits())));
    }

    /// LoHuWiKa#191: `open_head` reads no block; `rows` finds every damage `open` finds.
    #[test]
    fn rows_after_the_head_refuse_damaged_blocks() {
        let bin = Output {
            format: Format::Binary,
            extra: Some("key".to_owned()),
            ..Output::default()
        };
        let (packed, _) = written(&table(10_000), &bin);
        let damaged = "table file is damaged or incomplete";
        let head = u32::from_le_bytes(packed[12..16].try_into().expect("4")) as usize;
        let extra = u32::from_le_bytes(packed[20..24].try_into().expect("4")) as usize;
        let first = FIXED + head + extra;
        let end = packed.len() - BLOCK_HEAD - 8;
        // Head of the first block, one byte of its data, a byte of the last data block, the end
        // block (rows and count), a cut file.
        let mut cases: Vec<Vec<u8>> = [first, first + BLOCK_HEAD + 100, end - 1, end, end + 20]
            .iter()
            .map(|&at| {
                let mut b = packed.clone();
                b[at] ^= 0x10;
                b
            })
            .collect();
        cases.push(packed[..packed.len() - 1].to_vec());
        cases.push(packed[..first].to_vec());
        for (i, b) in cases.iter().enumerate() {
            let opened = AnyTable::open_head(io::Cursor::new(b), b.len() as u64);
            assert!(opened.is_ok(), "case {i}: head is fine");
            let e = rows_after_head(b).expect_err("damaged");
            assert_eq!(e.to_string(), damaged, "case {i}");
            assert_eq!(converted(b).expect_err("damaged").to_string(), damaged);
        }
        // A changed byte of the key text is found by `open_head` itself.
        let mut b = packed.clone();
        b[FIXED + head + 8] ^= 0x10;
        let e = AnyTable::open_head(io::Cursor::new(&b), b.len() as u64).err();
        assert_eq!(e.map(|e| e.to_string()).as_deref(), Some(damaged));
    }

    #[test]
    fn saved_columns_and_digits() {
        let t = table(3000);
        let o = Output {
            format: Format::Binary,
            digits: 9,
            save: Some(vec![0, 2]),
            ..Output::default()
        };
        let (packed, _) = written(&t, &o);
        let csv = String::from_utf8(converted(&packed).expect("valid")).expect("UTF-8");
        let mut lines = csv.lines();
        assert_eq!(lines.next(), Some("time,v(b)"));
        for (i, line) in lines.enumerate() {
            let (time, v) = line.split_once(',').expect("two columns");
            let want = t.rows().nth(i).expect("row")[2];
            assert_eq!(time, crate::csv::format_g10(i as f64 * 1e-6));
            let v: f64 = v.parse().expect("number");
            assert!(
                (v - want).abs() <= 1e-9 * want.abs() + 1e-10,
                "{i}: {v} {want}"
            );
        }
    }

    /// Straight lines go, the peak stays, the last row stays.
    #[test]
    fn thinning_keeps_peaks_and_ends() {
        let t = table(2000);
        let o = Output {
            thin: Some(1e-3),
            save: Some(vec![0, 2]),
            ..Output::default()
        };
        let (csv, w) = written(&t, &o);
        let csv = String::from_utf8(csv).expect("UTF-8");
        assert_eq!(w.before, 2000);
        assert_eq!(w.after, csv.lines().count() - 1);
        assert!(w.after < 10, "{}", w.after);
        let times: Vec<&str> = csv
            .lines()
            .skip(1)
            .map(|l| l.split(',').next().expect("time"))
            .collect();
        for kept in ["0", "0.0005", "0.001999"] {
            assert!(times.contains(&kept), "{kept} in {times:?}");
        }
        assert!(csv.contains("0.0005,4"), "peak value");
    }

    /// Rows `--thin 1e-3` writes of 3000 rows: time, and `v(a)` = `mid` +- `ripple`.
    fn thinned_ripple(mid: f64, ripple: f64) -> Written {
        use lohuwika_core::sim::circuit::{Sample, SimResult};
        let samples = (0..3000)
            .map(|i| Sample {
                time: f64::from(i) * 1e-6,
                volts: vec![
                    0.0,
                    if i % 2 == 0 {
                        mid + ripple
                    } else {
                        mid - ripple
                    },
                ],
                amps: vec![],
            })
            .collect();
        let r = SimResult {
            nodes: vec!["0".into(), "a".into()],
            samples,
            ..SimResult::default()
        };
        let o = Output {
            thin: Some(1e-3),
            save: Some(vec![0, 1]),
            ..Output::default()
        };
        written(&Table::from_samples(&r), &o).1
    }

    // LoHuWiKa#185: tolerance is `e` x largest magnitude + 1e-6, so a 1e-10 ripple on a
    // 1e-9 peak goes. Without the 1e-6 every row stayed.
    #[test]
    fn thinning_tolerance_has_the_absolute_1e_6() {
        let w = thinned_ripple(0.9e-9, 1e-10);
        assert_eq!(w.before, 3000);
        assert_eq!(w.after, 4, "kept {} of {}", w.after, w.before);
    }

    // LoHuWiKa#185: a ripple above 1e-6 + e x peak still keeps every row.
    #[test]
    fn thinning_keeps_ripple_above_the_tolerance() {
        let w = thinned_ripple(0.0, 2e-6);
        assert_eq!((w.before, w.after), (3000, 3000));
    }

    /// Times of the rows `Thinner` keeps out of `rows` (2 columns), the last row included.
    fn thinned(tol: f64, rows: &[f64]) -> Vec<f64> {
        let mut t = Thinner::new(vec![0.0, tol]);
        let mut kept = t.rows(rows, 2);
        kept.extend(t.finish());
        kept.chunks_exact(2).map(|r| r[0]).collect()
    }

    // LoHuWiKa#184: rows on one straight line are still written every THIN_WINDOW rows.
    #[test]
    fn thinning_writes_a_row_after_the_window() {
        let rows: Vec<f64> = (0..3000)
            .flat_map(|k| [f64::from(k), f64::from(k)])
            .collect();
        assert_eq!(thinned(1e-6, &rows), [0.0, 1000.0, 2000.0, 2999.0]);
    }

    // LoHuWiKa#184: a NaN value is never dropped, and rows at the same time are all kept.
    #[test]
    fn thinning_keeps_nan_values_and_equal_times() {
        let rows: Vec<f64> = (0..10)
            .flat_map(|k| [f64::from(k), if k == 5 { f64::NAN } else { f64::from(k) }])
            .collect();
        let times = thinned(1.0, &rows);
        assert!(times.contains(&5.0), "{times:?}");
        assert_eq!(
            thinned(1.0, &[1.0, 0.0, 1.0, 0.0, 1.0, 0.0]),
            [1.0, 1.0, 1.0]
        );
    }
}
