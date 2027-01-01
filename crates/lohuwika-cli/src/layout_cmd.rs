// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika layout <tool> <board> [options]` (LoHuWiKa#032). Format: `docs/api/layout.md`.

use std::io::Write;
use std::path::PathBuf;

use lohuwika_layout::config::{DEFAULT_NAME, OLD_DEFAULT_NAME};
use lohuwika_layout::dc::ipc::DEFAULT_DELTA_T;
use lohuwika_layout::thermal::output::image_names;
use lohuwika_layout::{baseline_path, run, Detail, Options};

use crate::outputs::Files;
use crate::usage_error;

pub(crate) fn layout_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if args.first().is_some_and(|a| a == "scenario") {
        return scenario_command(&args[1..], out, err);
    }
    let mut positional: Vec<&str> = Vec::new();
    let mut opts = Options::new("", "");
    let mut ipc_check = false;
    let (mut apply, mut dry_run) = (false, false);
    let mut delta_t = None;
    let mut k = 0;
    while k < args.len() {
        let a = args[k].as_str();
        let mut value = |name: &str| -> Result<String, i32> {
            k += 1;
            match args.get(k) {
                // `--freq ""` reaches the tool: E0944 of `field` (LoHuWiKa#047).
                Some(v) if !v.is_empty() || name == "--freq" => Ok(v.clone()),
                _ => Err(usage_error(err, &format!("option {name} needs a value"))),
            }
        };
        match a {
            "--config" | "--group" | "--loss-out" | "--png" | "--png-dir" | "--view" | "--csv"
            | "--ref-net" | "--sim" | "--nets" | "--assign" | "--victims" | "--freq"
            | "--netlist" | "--reduce" | "--ports" | "--fmax" | "-o" => {
                let v = match value(a) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                match a {
                    "--config" => opts.config = Some(PathBuf::from(v)),
                    "--group" => opts.group = Some(v),
                    "--loss-out" => opts.loss_out = Some(PathBuf::from(v)),
                    "--png" => opts.png = Some(PathBuf::from(v)),
                    "--png-dir" => opts.png_dir = Some(PathBuf::from(v)),
                    "--csv" => opts.csv = Some(PathBuf::from(v)),
                    "--netlist" => opts.netlist = Some(PathBuf::from(v)),
                    "--sim" => opts.sim = Some(PathBuf::from(v)),
                    "--assign" => opts.assign = Some(v),
                    "--freq" => opts.freq = Some(v),
                    "--reduce" => opts.reduce = Some(v),
                    "--ports" => opts.ports = Some(v),
                    "--fmax" => opts.fmax = Some(v),
                    "-o" => opts.out = Some(PathBuf::from(v)),
                    "--nets" | "--victims" => {
                        let names = v.split(',').map(|n| n.trim().to_owned());
                        let names: Vec<String> = names.filter(|n| !n.is_empty()).collect();
                        if a == "--nets" {
                            opts.nets = names;
                        } else if names.is_empty() {
                            return usage_error(err, "option --victims needs a value");
                        } else {
                            opts.victims = names;
                        }
                    }
                    "--view" => opts.view = Some(PathBuf::from(v)),
                    _ => opts.ref_net = Some(v),
                }
            }
            "--detail" => match value(a).as_deref() {
                Ok("full") => opts.detail = Detail::Full,
                Ok("summary") => opts.detail = Detail::Summary,
                Ok(other) => {
                    return usage_error(
                        err,
                        &format!("--detail must be 'full' or 'summary', got '{other}'"),
                    )
                }
                Err(code) => return *code,
            },
            "--delta-t" | "--t-end" | "--png-every" => match value(a) {
                Ok(v) => match v.parse::<f64>() {
                    Ok(t) => match a {
                        "--t-end" => opts.t_end = Some(t),
                        "--png-every" => opts.png_every = Some(t),
                        _ => delta_t = Some(t),
                    },
                    Err(_) => return usage_error(err, &format!("{a}: cannot read value '{v}'")),
                },
                Err(code) => return code,
            },
            "--ipc-check" => ipc_check = true,
            "--steady" => opts.steady = true,
            "--suggest" => opts.suggest = true,
            "--dc" => opts.dc = true,
            "--strict" => opts.strict = true,
            "--json" => opts.json = true,
            "--reference" => opts.reference = true,
            "--apply" => apply = true,
            "--dry-run" => dry_run = true,
            "--save-config" => opts.save_config = true,
            "--save-baseline" => opts.save_baseline = true,
            "--compare" => opts.compare = true,
            _ if a.starts_with('-') => return usage_error(err, &format!("unknown option '{a}'")),
            _ => positional.push(a),
        }
        k += 1;
    }
    let [tool, board] = positional[..] else {
        return usage_error(
            err,
            "layout needs a tool and a board file: lohuwika layout <tool> <board.kicad_pcb>",
        );
    };
    for (name, given) in [("--strict", opts.strict), ("--delta-t", delta_t.is_some())] {
        if given && !ipc_check {
            return usage_error(err, &format!("{name} needs --ipc-check"));
        }
    }
    if dry_run && !apply {
        return usage_error(err, "--dry-run needs --apply");
    }
    if apply && !opts.reference {
        return usage_error(err, "--apply needs --reference");
    }
    if apply && opts.assign.is_some() {
        return usage_error(err, "--apply does not work with --assign");
    }
    opts.ipc_check = ipc_check.then(|| delta_t.unwrap_or(DEFAULT_DELTA_T));
    opts.tool = tool.to_owned();
    opts.board = PathBuf::from(board);
    let path = |p: &Option<PathBuf>| p.clone().unwrap_or_default();
    let mut files = Files::default()
        .output("--loss-out", path(&opts.loss_out))
        .output("--png", path(&opts.png))
        .output("--view", path(&opts.view))
        .output("--csv", path(&opts.csv))
        .output("--netlist", path(&opts.netlist))
        .output("-o", path(&opts.out))
        .input("the board", &opts.board)
        .config(
            opts.config.as_deref(),
            &opts.board,
            [DEFAULT_NAME, OLD_DEFAULT_NAME],
        )
        .input("the file of --sim", path(&opts.sim));
    if let (Some(dir), Some(end), Some(every)) = (&opts.png_dir, opts.t_end, opts.png_every) {
        // Values that make no images are refused later.
        if end.is_finite() && every > 0.0 {
            for name in image_names(end, every) {
                files = files.output("--png-dir", dir.join(name));
            }
        }
    }
    let files = if opts.netlist.is_some() && (opts.compare || opts.save_baseline) {
        let baseline = baseline_path(&opts.board, &opts.tool, opts.group.as_deref());
        files.input("the baseline", baseline)
    } else {
        files
    };
    if let Some(text) = files.clash() {
        return usage_error(err, &text);
    }
    if apply {
        match crate::apply_cmd::apply(&opts, dry_run) {
            Ok(plan) => opts.apply = Some(plan),
            Err(e) => {
                let _ = writeln!(err, "{e}");
                return e.exit;
            }
        }
    }
    match run(&opts) {
        Ok(o) => {
            let _ = out.write_all(o.stdout.as_bytes());
            o.exit
        }
        Err(e) => {
            let _ = writeln!(err, "{e}");
            e.exit
        }
    }
}

/// `lohuwika layout scenario <file.toml> [--out <dir>]` (LoHuWiKa#039).
fn scenario_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let (mut file, mut folder) = (None, None);
    let mut args = args.iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--out" => match args.next().filter(|v| !v.is_empty()) {
                Some(v) => folder = Some(PathBuf::from(v)),
                None => return usage_error(err, "option --out needs a value"),
            },
            _ if a.starts_with('-') => return usage_error(err, &format!("unknown option '{a}'")),
            _ if file.is_none() => file = Some(PathBuf::from(a)),
            _ => return usage_error(err, &format!("unexpected argument '{a}'")),
        }
    }
    let Some(file) = file else {
        return usage_error(
            err,
            "layout scenario needs a scenario file: lohuwika layout scenario <file.toml>",
        );
    };
    match lohuwika_layout::scenario::run(&file, folder.as_deref()) {
        Ok(o) => {
            let _ = out.write_all(o.stdout.as_bytes());
            o.exit
        }
        Err(e) => {
            let _ = writeln!(err, "{e}");
            e.exit
        }
    }
}
