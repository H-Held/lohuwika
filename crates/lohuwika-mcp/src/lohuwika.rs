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

fn run_version(bin: &Path) -> Result<String, String> {
    let mut child = Command::new(bin)
        .args(["--version", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start LoHuWiKa {}: {e}", bin.display()))?;
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() < VERSION_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "LoHuWiKa did not answer --version --json within {} s",
                    VERSION_TIMEOUT.as_secs()
                ));
            }
            Err(e) => return Err(format!("cannot run LoHuWiKa: {e}")),
        }
    };
    let mut out = String::new();
    if let Some(mut s) = child.stdout.take() {
        s.read_to_string(&mut out)
            .map_err(|_| "LoHuWiKa gave no valid version: output is not UTF-8".to_owned())?;
    }
    if !status.success() {
        return Err(format!(
            "LoHuWiKa gave no valid version: --version --json ended with {status}"
        ));
    }
    Ok(out)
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
