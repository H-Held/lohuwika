// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika route <board.kicad_pcb> [options]` (LoHuWiKa#107). Format: `docs/api/route.md`.

use std::io::Write;
use std::path::PathBuf;

use lohuwika_route::config::{DEFAULT_NAME, OLD_DEFAULT_NAME};
use lohuwika_route::{run, Options};

use crate::outputs::Files;
use crate::pdf_report::list_arg;
use crate::{interrupt, usage_error};

pub(crate) fn route_command(args: &[String], _out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut board: Option<&str> = None;
    let mut opts = Options::new("");
    let mut k = 0;
    while k < args.len() {
        let a = args[k].as_str();
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_owned())),
            _ => (a, None),
        };
        let takes_value = matches!(
            name,
            "--out"
                | "--threads"
                | "--grid"
                | "--nets"
                | "--max-passes"
                | "--json"
                | "--config"
                | "--progress"
                | "--stitch"
                | "--shield"
        );
        let value = if takes_value {
            match inline {
                Some(v) => Some(v),
                None => {
                    k += 1;
                    args.get(k).cloned()
                }
            }
        } else {
            if inline.is_some() {
                return usage_error(err, &format!("option {name} takes no value"));
            }
            None
        };
        if takes_value && value.as_deref().map_or(true, str::is_empty) {
            return usage_error(err, &format!("option {name} needs a value"));
        }
        let v = value.unwrap_or_default();
        let number = |what: &str| -> Result<usize, String> {
            v.parse::<usize>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("{what} must be a whole number > 0, got '{v}'"))
        };
        match name {
            "--out" => opts.out = Some(PathBuf::from(&v)),
            "--json" => opts.json = Some(PathBuf::from(&v)),
            "--config" => opts.config = Some(PathBuf::from(&v)),
            "--threads" => match number("--threads") {
                Ok(n) => opts.threads = n,
                Err(m) => return usage_error(err, &m),
            },
            "--max-passes" => match number("--max-passes") {
                Ok(n) => opts.max_passes = n,
                Err(m) => return usage_error(err, &m),
            },
            "--grid" => match v.parse::<f64>() {
                Ok(g) => opts.grid = g,
                Err(_) => {
                    // Same check and text as the library: not a number is not > 0.
                    let _ = writeln!(err, "error E1361: --grid must be > 0 and ≤ 1 mm");
                    return lohuwika_route::EXIT_USAGE;
                }
            },
            "--nets" => {
                opts.nets = Some(list_arg(&v));
            }
            "--progress" => match v.as_str() {
                "json" => opts.progress_json = true,
                "text" => opts.progress_json = false,
                other => {
                    return usage_error(
                        err,
                        &format!("--progress must be 'text' or 'json', got '{other}'"),
                    )
                }
            },
            "--resume" => opts.resume = true,
            "--via-pullback" => opts.post.via_pullback = true,
            "--zone-vias" => opts.post.zone_vias = true,
            "--stitch" => opts.post.stitch = Some(v),
            "--shield" => match v.split_once(',') {
                Some((a, b))
                    if !a.trim().is_empty()
                        && !b.trim().is_empty()
                        && !b.contains(',')
                        && a.trim() != b.trim() =>
                {
                    opts.post.shield = Some((a.trim().to_owned(), b.trim().to_owned()))
                }
                _ => {
                    return usage_error(
                        err,
                        &format!(
                            "--shield needs two different nets <victim>,<aggressor>, got '{v}'"
                        ),
                    )
                }
            },
            _ if a.starts_with('-') => return usage_error(err, &format!("unknown option '{a}'")),
            _ => {
                if board.is_some() {
                    return usage_error(err, &format!("unexpected argument '{a}'"));
                }
                board = Some(a);
            }
        }
        k += 1;
    }
    let Some(board) = board else {
        return usage_error(
            err,
            "route needs a board file: lohuwika route <board.kicad_pcb>",
        );
    };
    opts.board = PathBuf::from(board);
    let files = Files::default()
        .output("--out", opts.out_path())
        .output("--json", opts.json.clone().unwrap_or_default())
        .config(
            opts.config.as_deref(),
            &opts.board,
            [DEFAULT_NAME, OLD_DEFAULT_NAME],
        );
    // `--out` with the board is E1363 of the router.
    let board = Files::default()
        .output("--json", opts.json.clone().unwrap_or_default())
        .input("the board", &opts.board);
    if let Some(text) = files.clash().or_else(|| board.clash()) {
        return usage_error(err, &text);
    }
    // Ctrl+C: the router saves the state and stops (exit 130).
    let stop = interrupt::begin();
    match run(&opts, err, stop) {
        Ok(r) => r.exit,
        Err(e) => {
            let _ = writeln!(err, "{e}");
            e.exit
        }
    }
}
