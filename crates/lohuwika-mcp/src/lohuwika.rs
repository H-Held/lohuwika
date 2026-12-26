// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Find the `lohuwika` binary and check its version (`lohuwika --version --json`,
//! LoHuWiKa#020).

use lohuwika_core::version::{check_against, API_VERSION};
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// LoHuWiKa API this build of `lohuwika-mcp` needs.
pub const EXPECTED_API: &str = API_VERSION;
/// Text when no binary is found.
pub const NOT_FOUND: &str = "LoHuWiKa not found: install it or set LOHUWIKA_BIN";
/// Time limit for `lohuwika --version --json`.
pub const VERSION_TIMEOUT: Duration = Duration::from_secs(10);

/// Result of the LoHuWiKa check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LohuwikaStatus {
    /// Compatible LoHuWiKa.
    Ok {
        /// Binary used.
        path: PathBuf,
        /// `version` of the JSON.
        version: String,
        /// `api` of the JSON.
        api: String,
    },
    /// No binary; text says what to do.
    NotFound(String),
    /// Found, but the API does not fit (text of `CompatError`).
    Incompatible {
        /// `version` of the JSON.
        version: String,
        /// `api` of the JSON.
        api: String,
        /// Text of LoHuWiKa#020 `CompatError`.
        text: String,
    },
    /// Found, but it gave no valid version.
    Error(String),
}

impl LohuwikaStatus {
    /// Short text for `get_status` and the start log.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Ok { version, api, .. } => format!("LoHuWiKa {version} (api {api})"),
            Self::NotFound(t) | Self::Error(t) => t.clone(),
            Self::Incompatible { text, .. } => text.clone(),
        }
    }
}

/// The binary: `LOHUWIKA_BIN` if set (`lohuwika_bin`), else `lohuwika` in `PATH`.
///
/// # Errors
/// [`NOT_FOUND`], or `LoHuWiKa not found at <path> (LOHUWIKA_BIN)` for a wrong
/// `LOHUWIKA_BIN`.
pub fn find(lohuwika_bin: Option<&OsString>, path: Option<&OsString>) -> Result<PathBuf, String> {
    if let Some(bin) = lohuwika_bin.filter(|b| !b.is_empty()) {
        let p = PathBuf::from(bin);
        if p.is_file() {
            return Ok(p);
        }
        return Err(format!(
            "LoHuWiKa not found at {} (LOHUWIKA_BIN)",
            p.display()
        ));
    }
    let name = format!("lohuwika{}", std::env::consts::EXE_SUFFIX);
    path.into_iter()
        .flat_map(std::env::split_paths)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .ok_or_else(|| NOT_FOUND.to_owned())
}

/// Run `<bin> --version --json` and apply the compatibility rule of LoHuWiKa#020.
#[must_use]
pub fn check(bin: &Path, client_version: &str) -> LohuwikaStatus {
    let out = match run_version(bin) {
        Ok(o) => o,
        Err(e) => return LohuwikaStatus::Error(e),
    };
    let v: serde_json::Value = match serde_json::from_str(out.trim()) {
        Ok(v) => v,
        Err(_) => {
            return LohuwikaStatus::Error(
                "LoHuWiKa gave no valid version: output of --version --json is not JSON".into(),
            )
        }
    };
    let field = |k: &str| {
        v.get(k)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    let (Some(name), Some(version), Some(api)) = (field("name"), field("version"), field("api"))
    else {
        return LohuwikaStatus::Error(
            "LoHuWiKa gave no valid version: fields name, version or api missing".into(),
        );
    };
    if name != "lohuwika" {
        return LohuwikaStatus::Error(format!(
            "LoHuWiKa gave no valid version: name is '{name}', not 'lohuwika'"
        ));
    }
    match check_against(&api, &version, "lohuwika-mcp", client_version, EXPECTED_API) {
        Ok(()) => LohuwikaStatus::Ok {
            path: bin.to_owned(),
            version,
            api,
        },
        Err(e) => LohuwikaStatus::Incompatible {
            version,
            api,
            text: e.to_string(),
        },
    }
}

/// Most bytes read from `--version --json`.
const MAX_VERSION_OUTPUT: u64 = 1024 * 1024;

fn run_version(bin: &Path) -> Result<String, String> {
    let timeout = || {
        format!(
            "LoHuWiKa did not answer --version --json within {} s",
            VERSION_TIMEOUT.as_secs()
        )
    };
    let mut child = Command::new(bin)
        .args(["--version", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start LoHuWiKa {}: {e}", bin.display()))?;
    let end = Instant::now() + VERSION_TIMEOUT;
    // Read in a thread: a full pipe must not block the child, and a child that leaves the
    // pipe open (for example to a grandchild) must not block us.
    let (tx, rx) = std::sync::mpsc::channel();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let r = out
                .take(MAX_VERSION_OUTPUT)
                .read_to_end(&mut buf)
                .map(|_| buf);
            let _ = tx.send(r);
        });
    }
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(timeout());
            }
            Err(e) => return Err(format!("cannot run LoHuWiKa: {e}")),
        }
    };
    let left = end.saturating_duration_since(Instant::now());
    let out = match rx.recv_timeout(left) {
        Ok(Ok(b)) => b,
        Ok(Err(e)) => return Err(format!("cannot run LoHuWiKa: {e}")),
        Err(_) => return Err(timeout()),
    };
    if !status.success() {
        return Err(format!(
            "LoHuWiKa gave no valid version: --version --json ended with {status}"
        ));
    }
    String::from_utf8(out)
        .map_err(|_| "LoHuWiKa gave no valid version: output is not UTF-8".to_owned())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn find_prefers_lohuwika_bin_and_names_a_wrong_one() {
        let missing = OsString::from("/no/such/dir/lohuwika");
        assert_eq!(
            find(Some(&missing), None).unwrap_err(),
            "LoHuWiKa not found at /no/such/dir/lohuwika (LOHUWIKA_BIN)"
        );
        assert_eq!(find(None, None).unwrap_err(), NOT_FOUND);
        assert_eq!(
            find(
                Some(&OsString::new()),
                Some(&OsString::from("/no/such/dir"))
            )
            .unwrap_err(),
            NOT_FOUND
        );
    }
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod run_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn script(name: &str, body: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lohuwika-mcp-run-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[test]
    fn large_output_does_not_block() {
        // 200 KiB of output: more than a pipe holds.
        let big = script("big", "head -c 204800 /dev/zero | tr '\\0' x; echo");
        let t = Instant::now();
        assert_eq!(
            check(&big, "0.1.0"),
            LohuwikaStatus::Error(
                "LoHuWiKa gave no valid version: output of --version --json is not JSON".into()
            )
        );
        assert!(t.elapsed() < Duration::from_secs(5));
    }

    /// About 10 s (the time limit): medium class.
    mod speed_medium {
        use super::*;

        #[test]
        fn a_pipe_kept_open_by_a_grandchild_ends_at_the_limit() {
            let ok = version_ok_json();
            let kept = script("kept", &format!("(sleep 30 &) ; echo '{ok}'"));
            let t = Instant::now();
            assert_eq!(
                check(&kept, "0.1.0"),
                LohuwikaStatus::Error(
                    "LoHuWiKa did not answer --version --json within 10 s".into()
                )
            );
            assert!(t.elapsed() <= VERSION_TIMEOUT + Duration::from_secs(2));
        }
    }

    fn version_ok_json() -> &'static str {
        r#"{"api":"0.1","name":"lohuwika","version":"0.1.0"}"#
    }
}
