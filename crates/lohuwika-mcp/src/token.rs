// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Session and owner tokens: random values, files readable only by the current user,
//! comparison in constant time.
//!
//! Limit: a process of the same OS user can read the files. The tokens protect against
//! other users and against web pages, not against own programs.

use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Random bytes per token (256 bit).
pub const TOKEN_BYTES: usize = 32;
/// File name of the session token in the state folder.
pub const SESSION_FILE: &str = "session-token";
/// File name of the owner token in the state folder.
pub const OWNER_FILE: &str = "owner-token";
/// File name of the control channel address in the state folder.
pub const CONTROL_FILE: &str = "control-addr";

/// A token. `Debug` and `Display` never show the value.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// New random token: [`TOKEN_BYTES`] bytes from the system random source, as hex.
    ///
    /// # Errors
    /// Text when the system random source fails.
    pub fn random() -> Result<Self, String> {
        let mut b = [0u8; TOKEN_BYTES];
        getrandom::fill(&mut b).map_err(|e| format!("no random numbers from the system: {e}"))?;
        Ok(Self(b.iter().map(|x| format!("{x:02x}")).collect()))
    }

    /// The value. Only for writing the file and for comparing.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Constant-time comparison with a candidate (time depends only on the lengths).
    #[must_use]
    pub fn matches(&self, candidate: &str) -> bool {
        ct_eq(self.0.as_bytes(), candidate.as_bytes())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<hidden>)")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<hidden>")
    }
}

/// Equal bytes, without early exit on the first difference.
///
/// ```
/// use lohuwika_mcp::token::ct_eq;
/// assert!(ct_eq(b"abc", b"abc"));
/// assert!(!ct_eq(b"abc", b"abd"));
/// assert!(!ct_eq(b"abc", b"ab"));
/// ```
#[must_use]
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut d = 0u8;
    for (x, y) in a.iter().zip(b) {
        d |= x ^ y;
    }
    std::hint::black_box(d) == 0
}

/// Default state folder of one `serve` process: `$XDG_RUNTIME_DIR/lohuwika-mcp/<pid>`,
/// else `<cache>/lohuwika-mcp/<pid>` (`~/.cache` on Linux, `~/Library/Caches` on macOS,
/// `%LOCALAPPDATA%` on Windows).
#[must_use]
pub fn default_state_dir() -> PathBuf {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        env("LOCALAPPDATA").unwrap_or_else(std::env::temp_dir)
    } else if let Some(r) = env("XDG_RUNTIME_DIR") {
        r
    } else if cfg!(target_os = "macos") {
        env("HOME").map_or_else(std::env::temp_dir, |h| h.join("Library/Caches"))
    } else {
        env("XDG_CACHE_HOME")
            .or_else(|| env("HOME").map(|h| h.join(".cache")))
            .unwrap_or_else(std::env::temp_dir)
    };
    base.join("lohuwika-mcp")
        .join(std::process::id().to_string())
}

/// Create `dir` and its missing parents; on Unix new folders get mode 0700.
///
/// # Errors
/// `cannot create state folder <dir>: <reason>`.
pub fn create_private_dir(dir: &Path) -> Result<(), String> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir)
        .map_err(|e| format!("cannot create state folder {}: {e}", dir.display()))
}

/// Write `text` to a new file at `path` that only the current user can read and write.
/// An old file at `path` (also a link) is removed first; the new file is created
/// exclusively, so no link is followed. Unix: mode 0600, checked after writing.
/// Windows: inheritance removed, only the current user's SID gets access (`icacls`),
/// before the value is written.
///
/// # Errors
/// `cannot write <path>: <reason>` or `cannot protect <path>: <reason>`; the file is
/// removed again.
pub fn write_private_file(path: &Path, text: &str) -> Result<(), String> {
    let wr = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(wr(e)),
    }
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(path).map_err(wr)?;
    let r = protect(path)
        .and_then(|()| f.write_all(text.as_bytes()).map_err(wr))
        .and_then(|()| f.sync_all().map_err(wr))
        .and_then(|()| check_private(path));
    if r.is_err() {
        drop(f);
        let _ = fs::remove_file(path);
    }
    r
}

#[cfg(unix)]
fn protect(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(unix)]
fn check_private(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let m = fs::symlink_metadata(path)
        .map_err(|e| format!("cannot protect {}: {e}", path.display()))?;
    let mode = m.permissions().mode() & 0o777;
    if !m.is_file() || mode != 0o600 {
        return Err(format!(
            "cannot protect {}: mode is {mode:o}, not 600",
            path.display()
        ));
    }
    Ok(())
}

/// SID of the current user, from `whoami /user /fo csv /nh`.
#[cfg(windows)]
fn current_sid() -> Result<String, String> {
    let out = std::process::Command::new("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .map_err(|e| format!("whoami: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.trim()
        .rsplit(',')
        .next()
        .map(|s| s.trim().trim_matches('"').to_owned())
        .filter(|s| s.starts_with("S-1-"))
        .ok_or_else(|| "whoami gave no user SID".to_owned())
}

#[cfg(windows)]
fn protect(path: &Path) -> Result<(), String> {
    let err = |m: String| format!("cannot protect {}: {m}", path.display());
    let sid = current_sid().map_err(err)?;
    let out = std::process::Command::new("icacls")
        .arg(path)
        .args(["/inheritance:r", "/grant:r"])
        .arg(format!("*{sid}:(R,W,D)"))
        .output()
        .map_err(|e| err(format!("icacls: {e}")))?;
    if !out.status.success() {
        return Err(err(format!(
            "icacls: {}",
            String::from_utf8_lossy(&out.stdout).trim()
        )));
    }
    Ok(())
}

#[cfg(windows)]
fn check_private(_path: &Path) -> Result<(), String> {
    Ok(())
}

/// Files of one `serve` process; [`StateDir::cleanup`] removes them.
#[derive(Debug, Clone)]
pub struct StateDir {
    /// The folder.
    pub dir: PathBuf,
    /// Files written so far.
    pub files: Vec<PathBuf>,
}

impl StateDir {
    /// Create the folder.
    ///
    /// # Errors
    /// See [`create_private_dir`].
    pub fn create(dir: PathBuf) -> Result<Self, String> {
        create_private_dir(&dir)?;
        Ok(Self {
            dir,
            files: Vec::new(),
        })
    }

    /// Write a private file `name` in the folder; returns its path.
    ///
    /// # Errors
    /// See [`write_private_file`].
    pub fn write(&mut self, name: &str, text: &str) -> Result<PathBuf, String> {
        let p = self.dir.join(name);
        write_private_file(&p, text)?;
        self.files.push(p.clone());
        Ok(p)
    }

    /// Remove the files and, if then empty, the folder. Errors are ignored.
    pub fn cleanup(&self) {
        for f in &self.files {
            let _ = fs::remove_file(f);
        }
        let _ = fs::remove_dir(&self.dir);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_hex_and_hidden() {
        let a = Secret::random().unwrap();
        let b = Secret::random().unwrap();
        assert_ne!(a, b);
        assert_eq!(a.expose().len(), 2 * TOKEN_BYTES);
        assert!(a.expose().bytes().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(format!("{a} {a:?}"), "<hidden> Secret(<hidden>)");
        assert!(a.matches(a.expose()));
        assert!(!a.matches(b.expose()));
        assert!(!a.matches(""));
    }

    #[cfg(unix)]
    #[test]
    fn private_file_replaces_a_link_without_following_it() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("lohuwika-mcp-tok-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        create_private_dir(&d).unwrap();
        let target = d.join("target");
        fs::write(&target, "keep").unwrap();
        let link = d.join("tok");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        write_private_file(&link, "secret").unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "keep");
        assert_eq!(fs::read_to_string(&link).unwrap(), "secret");
        let mode = fs::symlink_metadata(&link).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let dmode = fs::metadata(&d).unwrap().permissions().mode() & 0o777;
        assert_eq!(dmode, 0o700);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn unwritable_place_is_an_error() {
        let p = Path::new("/no/such/dir/lohuwika-mcp/tok");
        let e = write_private_file(p, "x").unwrap_err();
        assert!(
            e.starts_with("cannot write /no/such/dir/lohuwika-mcp/tok: "),
            "{e}"
        );
    }
}
