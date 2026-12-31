// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika mech modal <board> [options]` (LoHuWiKa#103). Format: `docs/api/mech.md`.

use std::io::Write;
use std::path::PathBuf;

use lohuwika_layout::mech::config::{DEFAULT_NAME, OLD_DEFAULT_NAME};
use lohuwika_layout::mech::{image_name, modal, ModalOptions, MAX_MODES};

use crate::outputs::Files;
use crate::usage_error;

pub(crate) fn mech_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut positional: Vec<&str> = Vec::new();
    let mut opts = ModalOptions::new("");
    let mut k = 0;
    while k < args.len() {
        let a = args[k].as_str();
        match a {
            "--modes" | "--config" | "--json" | "--png-dir" => {
                k += 1;
                let Some(v) = args.get(k).filter(|v| !v.is_empty()) else {
                    return usage_error(err, &format!("option {a} needs a value"));
                };
                match a {
                    "--modes" => match v.parse::<i64>() {
                        Ok(n) => opts.modes = n,
                        Err(_) => {
                            let _ = writeln!(err, "error E1331: --modes must be 1..{MAX_MODES}");
                            return crate::EXIT_USAGE;
                        }
                    },
                    "--config" => opts.config = Some(PathBuf::from(v)),
                    "--json" => opts.json = Some(PathBuf::from(v)),
                    _ => opts.png_dir = Some(PathBuf::from(v)),
                }
            }
            _ if a.starts_with('-') => return usage_error(err, &format!("unknown option '{a}'")),
            _ => positional.push(a),
        }
        k += 1;
    }
    let [tool, board] = positional[..] else {
        return usage_error(
            err,
            "mech needs a tool and a board file: lohuwika mech modal <board.kicad_pcb>",
        );
    };
    if tool != "modal" {
        return usage_error(err, &format!("unknown mech tool '{tool}' (tools: modal)"));
    }
    opts.board = PathBuf::from(board);
    let mut files = Files::default()
        .output("--json", opts.json.clone().unwrap_or_default())
        .input("the board", &opts.board)
        .config(
            opts.config.as_deref(),
            &opts.board,
            [DEFAULT_NAME, OLD_DEFAULT_NAME],
        );
    if let Some(dir) = &opts.png_dir {
        // Another number of modes is E1331.
        let modes = usize::try_from(opts.modes).map_or(0, |n| n.min(MAX_MODES));
        for k in 1..=modes {
            files = files.output("--png-dir", dir.join(image_name(k)));
        }
    }
    if let Some(text) = files.clash() {
        return usage_error(err, &text);
    }
    match modal(&opts) {
        Ok(o) => {
            for n in &o.notices {
                let _ = writeln!(err, "{n}");
            }
            let _ = out.write_all(o.stdout.as_bytes());
            lohuwika_layout::EXIT_OK
        }
        Err(e) => {
            let _ = writeln!(err, "{e}");
            e.exit
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> (i32, String) {
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        let mut err = Vec::new();
        let code = mech_command(&args, &mut Vec::new(), &mut err);
        (code, String::from_utf8(err).expect("text"))
    }

    #[test]
    fn mech_takes_exactly_a_tool_and_a_board() {
        let need = "lohuwika: error: mech needs a tool and a board file: \
                    lohuwika mech modal <board.kicad_pcb>\nRun 'lohuwika --help' for usage.\n";
        for args in [&["modal"][..], &["modal", "a.kicad_pcb", "b.kicad_pcb"]] {
            assert_eq!(run(args), (2, need.to_owned()), "{args:?}");
        }
        // Two words pass the count; the next check is the name of the tool.
        let (code, text) = run(&["model", "a.kicad_pcb"]);
        assert_eq!(code, 2);
        assert!(text.contains("unknown mech tool 'model'"), "{text}");
    }
}
