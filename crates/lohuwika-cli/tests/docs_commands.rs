// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#076: every command of `docs/GETTING_STARTED.md` runs (R2), the guide names
//! only options of `lohuwika --help` and has no placeholders (R3), and the README links it
//! at the top (R4).
//!
//! Fenced blocks marked `sh` run on Linux and macOS, blocks marked `powershell` on
//! Windows. One process per block, in order, in one temp folder that holds a copy of
//! `examples/` (as the release archive does), with the `lohuwika` of this build first on
//! the `PATH`. `exit=<n>` after the language: the block must end with exit code `<n>`
//! (default 0). Blocks marked `install` are not run: they need the download or cargo;
//! this test supplies the installed `lohuwika` instead. `LOHUWIKA_TEST_POWERSHELL=pwsh`:
//! the `powershell` blocks on Linux too.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use support::ROOT;

/// Words that mark a section of a feature not there yet (R3).
const PLACEHOLDERS: [&str; 3] = ["coming soon", "TODO", "TBD"];

fn guide() -> String {
    support::repo_doc("docs/GETTING_STARTED.md").0
}

/// One fenced code block.
#[derive(Debug)]
struct Block {
    /// Language word, e.g. `sh`.
    lang: String,
    /// Expected exit code (`exit=<n>`, default 0).
    exit: i32,
    /// Marked `install`: not run.
    install: bool,
    /// Line of the opening fence (1-based).
    line: usize,
    text: String,
}

fn blocks(md: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut open: Option<Block> = None;
    for (k, l) in md.lines().enumerate() {
        let Some(info) = l.strip_prefix("```") else {
            if let Some(b) = open.as_mut() {
                b.text.push_str(l);
                b.text.push('\n');
            }
            continue;
        };
        if let Some(b) = open.take() {
            out.push(b);
            continue;
        }
        let mut words = info.split_whitespace();
        let lang = words.next().unwrap_or("").to_owned();
        let mut b = Block {
            lang,
            exit: 0,
            install: false,
            line: k + 1,
            text: String::new(),
        };
        for w in words {
            if w == "install" {
                b.install = true;
            } else if let Some(n) = w.strip_prefix("exit=") {
                b.exit = n.parse().expect("exit=<n>");
            } else {
                panic!("line {}: unknown block word '{w}'", k + 1);
            }
        }
        open = Some(b);
    }
    assert!(open.is_none(), "unclosed code block");
    out
}

/// Language whose blocks run on this system; `powershell` also when
/// `LOHUWIKA_TEST_POWERSHELL` names a PowerShell program (e.g. `pwsh` on Linux).
fn shell_lang() -> &'static str {
    if cfg!(windows) || std::env::var_os("LOHUWIKA_TEST_POWERSHELL").is_some() {
        "powershell"
    } else {
        "sh"
    }
}

/// New empty temp folder with a copy of `examples/`.
fn work_dir() -> PathBuf {
    let dir = support::unique_temp_dir("lohuwika-docs");
    copy_dir(&Path::new(ROOT).join("examples"), &dir.join("examples"));
    dir
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create dir");
    for e in fs::read_dir(from).expect("read dir") {
        let e = e.expect("entry");
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()));
        } else {
            fs::copy(&p, to.join(e.file_name())).expect("copy");
        }
    }
}

/// `PATH` with the folder of the built `lohuwika` first.
fn path_env() -> std::ffi::OsString {
    let bin = Path::new(env!("CARGO_BIN_EXE_lohuwika"))
        .parent()
        .expect("bin dir")
        .to_path_buf();
    let old = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&old))).expect("PATH")
}

/// Run one block in `dir`; exit code, standard output and error.
fn run_block(b: &Block, dir: &Path) -> (i32, String) {
    let mut cmd = if b.lang == "powershell" {
        // Windows PowerShell turns standard error of native programs into
        // `NativeCommandError` records when it is redirected; only other errors count.
        // The exit code is the one of the last native command.
        let script = format!(
            "$global:LASTEXITCODE = 0\n$Error.Clear()\n{}\n$code = $LASTEXITCODE\n\
             $bad = @($Error | Where-Object {{ $_.FullyQualifiedErrorId -notlike 'NativeCommandError*' }})\n\
             if ($bad.Count -gt 0) {{ $bad | ForEach-Object {{ [Console]::Error.WriteLine($_.ToString()) }}; exit 99 }}\n\
             exit $code\n",
            b.text
        );
        let file = dir.join("guide-block.ps1");
        fs::write(&file, script).expect("script");
        let program =
            std::env::var("LOHUWIKA_TEST_POWERSHELL").unwrap_or_else(|_| "powershell".into());
        let mut c = Command::new(program);
        c.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&file);
        c
    } else {
        let mut c = Command::new("sh");
        c.arg("-e").arg("-c").arg(&b.text);
        c
    };
    let out = cmd
        .current_dir(dir)
        .env("PATH", path_env())
        .output()
        .expect("start shell");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), text)
}

/// Run all blocks of `lang` in `md`, in order; a message per failing block with the
/// block and its output.
fn run_guide(md: &str, lang: &str) -> Vec<String> {
    let dir = work_dir();
    let mut failures = Vec::new();
    for b in blocks(md) {
        if b.lang != lang || b.install {
            continue;
        }
        let (code, output) = run_block(&b, &dir);
        if code != b.exit {
            failures.push(format!(
                "block at line {} ended with exit code {code}, expected {}\n--- block ---\n{}--- output ---\n{output}",
                b.line, b.exit, b.text
            ));
        }
    }
    let _ = fs::remove_dir_all(&dir);
    failures
}

#[test]
fn c3_a_wrong_command_fails_with_block_and_output() {
    let lang = shell_lang();
    let md = format!("# x\n\n```{lang}\nlohuwika run no-such-file.cir\n```\n");
    let failures = run_guide(&md, lang);
    assert_eq!(failures.len(), 1, "{failures:?}");
    let f = &failures[0];
    assert!(
        f.starts_with("block at line 3 ended with exit code 1, expected 0"),
        "{f}"
    );
    assert!(
        f.contains("--- block ---\nlohuwika run no-such-file.cir\n"),
        "{f}"
    );
    assert!(
        f.contains("--- output ---\n") && f.contains("no-such-file.cir"),
        "{f}"
    );
    // A wrong expected exit code fails too.
    let md = format!("```{lang} exit=3\nlohuwika --version\n```\n");
    assert_eq!(run_guide(&md, lang).len(), 1);
}

#[test]
fn guide_has_blocks_for_both_systems() {
    let all = blocks(&guide());
    let run = |lang: &str| all.iter().filter(|b| b.lang == lang && !b.install).count();
    assert!(run("sh") >= 7, "sh blocks");
    assert_eq!(
        run("sh"),
        run("powershell"),
        "same steps on Linux and Windows"
    );
    let exits = |lang: &str| {
        all.iter()
            .filter(|b| b.lang == lang)
            .map(|b| b.exit)
            .collect::<Vec<_>>()
    };
    assert_eq!(exits("sh"), exits("powershell"));
}

#[test]
fn c4_no_placeholders() {
    let g = guide();
    for p in PLACEHOLDERS {
        assert!(!g.contains(p), "guide contains '{p}'");
    }
}

/// Options after `lohuwika` in the command blocks of `md` that `help` does not name.
fn unknown_options(md: &str, help: &str) -> Vec<String> {
    let mut unknown = Vec::new();
    for b in blocks(md) {
        if b.lang != "sh" && b.lang != "powershell" {
            continue;
        }
        for l in b.text.lines() {
            let Some(rest) = l.trim().strip_prefix("lohuwika ") else {
                continue;
            };
            for w in rest.split_whitespace().filter(|w| w.starts_with('-')) {
                let known = help
                    .split(|c: char| c.is_whitespace() || c == ',' || c == '[' || c == ']')
                    .any(|h| h == w);
                if !known {
                    unknown.push(w.to_owned());
                }
            }
        }
    }
    unknown
}

#[test]
fn c5_options_exist_in_help() {
    let help = support::cli(&["--help"]);
    assert_eq!(help.code, 0);
    assert_eq!(unknown_options(&guide(), &help.out), Vec::<String>::new());
    // The check finds a wrong option.
    let wrong = "```sh\nlohuwika run x.cir --outptu x.csv\n```\n";
    assert_eq!(unknown_options(wrong, &help.out), ["--outptu"]);
}

/// Error when `readme` has no link to the guide in its first 15 lines, or the linked
/// file is missing under `root`.
fn readme_link(readme: &str, root: &Path) -> Result<(), String> {
    let head: Vec<&str> = readme.lines().take(15).collect();
    let target = head
        .iter()
        .find_map(|l| {
            let i = l.find("](docs/GETTING_STARTED")?;
            let rest = &l[i + 2..];
            Some(rest[..rest.find(')')?].to_owned())
        })
        .ok_or("no getting started link in the first 15 lines")?;
    let path = target.split('#').next().unwrap_or("");
    if root.join(path).is_file() {
        Ok(())
    } else {
        Err(format!("link target {target} missing"))
    }
}

#[test]
fn c6_c7_readme_links_the_guide_at_the_top() {
    let root = Path::new(ROOT);
    let readme = fs::read_to_string(root.join("README.md")).expect("README");
    assert_eq!(readme_link(&readme, root), Ok(()));
    // C7: a broken link and a link too far down fail.
    let broken = readme.replace("](docs/GETTING_STARTED.md", "](docs/GETTING_STARTD.md");
    assert!(readme_link(&broken, root).is_err());
    let late = format!("{}{readme}", "x\n".repeat(15));
    assert_eq!(
        readme_link(&late, root),
        Err("no getting started link in the first 15 lines".into())
    );
}

#[test]
fn guide_links_resolve() {
    let (g, base) = support::repo_doc("docs/GETTING_STARTED.md");
    assert_eq!(support::broken_links(&g, &base), Vec::<String>::new());
}

mod speed_medium {
    use super::*;

    #[test]
    fn c1_c2_every_guide_command_runs() {
        let failures = run_guide(&guide(), shell_lang());
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
