// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#077: release archive scripts. The script of the running system (`package.sh` on
//! Linux, `package.ps1` on Windows) packs a small git repository with the real scripts and
//! the test binary (`LOHUWIKA_PACKAGE_BINARY`, no cargo build inside the test).

use crate::support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use support::{broken_links, repo_doc, ROOT};

#[cfg(windows)]
const ASSET: &str = "lohuwika-7.8.9-x86_64-pc-windows-msvc.zip";
#[cfg(not(windows))]
const ASSET: &str = "lohuwika-7.8.9-x86_64-unknown-linux-gnu.tar.gz";

/// Scratch git repository with the package scripts and the files they pack.
struct Repo(PathBuf);

impl Repo {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("lohuwika-package-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        for d in ["scripts", "examples/ci", "library/parts"] {
            fs::create_dir_all(p.join(d)).expect("dirs");
        }
        let root = Path::new(ROOT);
        for f in [
            "scripts/package.sh",
            "scripts/package.ps1",
            ".gitignore",
            ".gitattributes",
        ] {
            fs::copy(root.join(f), p.join(f)).expect("copy");
        }
        fs::write(
            p.join("Cargo.toml"),
            "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"7.8.9\"\n",
        )
        .expect("Cargo.toml");
        for f in [
            "LICENSE",
            "NOTICE",
            "THIRD_PARTY.md",
            "README.md",
            "CHANGELOG.md",
        ] {
            fs::write(p.join(f), format!("{f}\n")).expect("file");
        }
        fs::write(p.join("examples/ci/rc.cir"), "* rc\n.end\n").expect("example");
        fs::write(p.join("library/parts/r.toml"), "r = 1\n").expect("library");
        let r = Self(p);
        r.git(&["init", "-q"]);
        r.git(&["add", "-A"]);
        r.git(&["commit", "-q", "-m", "t"]);
        r
    }

    fn git(&self, args: &[&str]) {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
            .args(args)
            .current_dir(&self.0)
            .env("GIT_COMMITTER_DATE", "2026-01-02T03:04:05Z")
            .env("GIT_AUTHOR_DATE", "2026-01-02T03:04:05Z")
            .output()
            .expect("git");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn package(&self) -> Output {
        let script = if cfg!(windows) {
            "scripts/package.ps1"
        } else {
            "scripts/package.sh"
        };
        let mut c = if cfg!(windows) {
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script]);
            c
        } else {
            let mut c = Command::new("bash");
            c.arg(script);
            c
        };
        c.current_dir(&self.0)
            .env("LOHUWIKA_PACKAGE_BINARY", env!("CARGO_BIN_EXE_lohuwika"))
            .output()
            .expect("package script")
    }

    fn dist(&self, name: &str) -> PathBuf {
        self.0.join("dist").join(name)
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn ok(out: &Output) {
    assert!(
        out.status.success(),
        "package failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// SHA-256 of a file by the system tool.
fn sha256(path: &Path) -> String {
    let out = if cfg!(windows) {
        Command::new("powershell")
            .args(["-NoProfile", "-Command"])
            .arg(format!(
                "$s = [IO.File]::OpenRead('{}'); \
                 -join ([Security.Cryptography.SHA256]::Create().ComputeHash($s) | \
                 ForEach-Object {{ $_.ToString('x2') }}); $s.Dispose()",
                path.display()
            ))
            .output()
    } else {
        Command::new("sha256sum").arg(path).output()
    }
    .expect("hash tool");
    let text = String::from_utf8_lossy(&out.stdout);
    text.split_whitespace().next().unwrap_or("").to_owned()
}

/// Unpacks the archive into `dir` with the system tool.
fn unpack(archive: &Path, dir: &Path) {
    fs::create_dir_all(dir).expect("dir");
    let status = if cfg!(windows) {
        Command::new("powershell")
            .args(["-NoProfile", "-Command"])
            .arg(format!(
                "Add-Type -AssemblyName System.IO.Compression.FileSystem; \
                 [IO.Compression.ZipFile]::ExtractToDirectory('{}', '{}')",
                archive.display(),
                dir.display()
            ))
            .status()
    } else {
        Command::new("tar")
            .arg("-xzf")
            .arg(archive)
            .arg("-C")
            .arg(dir)
            .status()
    }
    .expect("unpack tool");
    assert!(status.success());
}

#[test]
fn c8_dirty_tree_stops_and_writes_nothing() {
    let r = Repo::new("c8");
    fs::write(r.0.join("README.md"), "changed\n").expect("edit");
    let out = r.package();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("package: working tree not clean"));
    assert!(!r.0.join("dist").exists());
}

fn releasing() -> (String, PathBuf) {
    repo_doc("docs/RELEASING.md")
}

#[test]
fn c10_releasing_doc_links_exist() {
    let (text, base) = releasing();
    assert_eq!(broken_links(&text, &base), Vec::<String>::new());
    for need in [
        "scripts/package.sh",
        "package.ps1",
        "SHA256SUMS",
        "gh release",
    ] {
        assert!(text.contains(need), "missing {need}");
    }
}

#[test]
fn c11_broken_link_is_found() {
    let (text, base) = releasing();
    let broken = format!("{text}\n[x](missing/file.md)\n");
    assert_eq!(broken_links(&broken, &base), ["missing/file.md"]);
}

mod speed_medium {
    use super::*;

    #[test]
    fn c1_c2_c3_c6_archive_contents_checksum_and_run() {
        let r = Repo::new("c1");
        ok(&r.package());
        let archive = r.dist(ASSET);
        let sums = fs::read_to_string(r.dist("SHA256SUMS")).expect("SHA256SUMS");
        assert_eq!(sums, format!("{}  {ASSET}\n", sha256(&archive)));
        let dir = r.0.join("unpacked");
        unpack(&archive, &dir);
        let top = dir.join(ASSET.trim_end_matches(".zip").trim_end_matches(".tar.gz"));
        let exe = top.join(if cfg!(windows) {
            "lohuwika.exe"
        } else {
            "lohuwika"
        });
        // Short alias and the binary of the old name are packed as well and run.
        let ext = if cfg!(windows) { ".exe" } else { "" };
        let aliases = ["lhw", "mspice"]; // alter-name-fallback
        for alias in aliases {
            let out = Command::new(top.join(format!("{alias}{ext}")))
                .arg("--version")
                .output()
                .expect("run packed alias");
            assert!(out.status.success(), "{alias}");
            assert!(String::from_utf8_lossy(&out.stdout).starts_with("LoHuWiKa "));
        }
        for f in [
            "LICENSE",
            "NOTICE",
            "THIRD_PARTY.md",
            "README.md",
            "CHANGELOG.md",
        ] {
            assert_eq!(fs::read_to_string(top.join(f)).expect(f).trim(), f);
        }
        assert!(top.join("examples/ci/rc.cir").is_file());
        assert!(top.join("library/parts/r.toml").is_file());
        assert!(!top.join("scripts").exists(), "only the listed files");
        #[cfg(not(windows))]
        {
            // Fixed entry order: part of the byte-identical archive on any machine (R3).
            let out = Command::new("tar")
                .arg("-tzf")
                .arg(&archive)
                .output()
                .expect("tar");
            let list: Vec<String> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(str::to_owned)
                .collect();
            let mut sorted = list.clone();
            sorted.sort();
            assert_eq!(list, sorted);
        }
        let out = Command::new(&exe)
            .arg("--version")
            .output()
            .expect("run unpacked lohuwika");
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).starts_with("LoHuWiKa "));
    }

    #[test]
    fn c4_changed_byte_no_longer_matches() {
        let r = Repo::new("c4");
        ok(&r.package());
        let archive = r.dist(ASSET);
        let mut bytes = fs::read(&archive).expect("archive");
        bytes[100] ^= 0xff;
        fs::write(&archive, bytes).expect("write");
        let sums = fs::read_to_string(r.dist("SHA256SUMS")).expect("SHA256SUMS");
        assert!(!sums.starts_with(&sha256(&archive)));
    }

    #[test]
    fn c5_same_commit_gives_same_bytes_and_one_sum_line() {
        let r = Repo::new("c5");
        ok(&r.package());
        let first = fs::read(r.dist(ASSET)).expect("archive");
        // Line of another archive stays; own line is replaced, not doubled.
        let other = "0000  lohuwika-7.8.9-other.zip\n";
        let sums = fs::read_to_string(r.dist("SHA256SUMS")).expect("sums");
        fs::write(r.dist("SHA256SUMS"), format!("{sums}{other}")).expect("sums");
        ok(&r.package());
        assert_eq!(fs::read(r.dist(ASSET)).expect("archive"), first);
        let sums = fs::read_to_string(r.dist("SHA256SUMS")).expect("sums");
        assert_eq!(sums.matches(ASSET).count(), 1);
        assert!(sums.contains(other), "{sums}");
    }

    #[test]
    fn c9_tag_must_match_the_version() {
        let r = Repo::new("c9");
        r.git(&["tag", "v9.9.9"]);
        let out = r.package();
        assert_eq!(out.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&out.stderr)
                .contains("package: tag v9.9.9 does not match Cargo.toml 7.8.9"),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!r.0.join("dist").exists());
        r.git(&["tag", "-d", "v9.9.9"]);
        r.git(&["tag", "v7.8.9"]);
        ok(&r.package());
    }

    #[test]
    fn missing_license_stops_and_missing_notice_is_allowed() {
        let r = Repo::new("lic");
        r.git(&["rm", "-q", "LICENSE"]);
        r.git(&["commit", "-q", "-m", "no licence"]);
        let out = r.package();
        assert_eq!(out.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("package: LICENSE missing"),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!r.dist(ASSET).exists());

        let r = Repo::new("notice");
        r.git(&["rm", "-q", "NOTICE"]);
        r.git(&["commit", "-q", "-m", "no notice"]);
        ok(&r.package());
        let dir = r.0.join("unpacked");
        unpack(&r.dist(ASSET), &dir);
        let top = dir.join(ASSET.trim_end_matches(".zip").trim_end_matches(".tar.gz"));
        assert!(top.join("LICENSE").is_file());
        assert!(!top.join("NOTICE").exists());
    }
}
