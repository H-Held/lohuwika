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
///
/// # Errors
/// `no folder for the token files: set --state-dir` when none of these is set. There is
/// no fallback to the shared temporary folder: another user could prepare it.
pub fn default_state_dir() -> Result<PathBuf, String> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        env("LOCALAPPDATA")
    } else if let Some(r) = env("XDG_RUNTIME_DIR") {
        Some(r)
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Caches"))
    } else {
        env("XDG_CACHE_HOME").or_else(|| env("HOME").map(|h| h.join(".cache")))
    };
    let base = base.ok_or("no folder for the token files: set --state-dir")?;
    Ok(base
        .join("lohuwika-mcp")
        .join(std::process::id().to_string()))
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
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let m = fs::symlink_metadata(path)
        .map_err(|e| format!("cannot protect {}: {e}", path.display()))?;
    let mode = m.permissions().mode() & 0o777;
    if !m.is_file() || mode != 0o600 || m.uid() != nix::unistd::getuid().as_raw() {
        return Err(format!(
            "cannot protect {}: mode is {mode:o}, not 600",
            path.display()
        ));
    }
    Ok(())
}

/// The state folder must be a real folder of the current user that nobody else can
/// enter. A folder of the user with wider rights is set to 0700.
#[cfg(unix)]
fn secure_dir(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let unsafe_dir = |why: &str| format!("unsafe state folder {}: {why}", dir.display());
    let m = fs::symlink_metadata(dir).map_err(|e| unsafe_dir(&e.to_string()))?;
    if m.file_type().is_symlink() {
        return Err(unsafe_dir("it is a link"));
    }
    if !m.is_dir() {
        return Err(unsafe_dir("not a folder"));
    }
    if m.uid() != nix::unistd::getuid().as_raw() {
        return Err(unsafe_dir("owned by another user"));
    }
    if m.permissions().mode() & 0o077 != 0 {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| unsafe_dir(&e.to_string()))?;
    }
    Ok(())
}

/// `%SystemRoot%\System32\<exe>`: never a program found through `PATH`.
#[cfg(windows)]
fn system_tool(exe: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join(exe)
}

/// SID of the current user, from `whoami /user /fo csv /nh`.
#[cfg(windows)]
fn current_sid() -> Result<String, String> {
    let out = std::process::Command::new(system_tool("whoami.exe"))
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
fn icacls(path: &Path, args: &[String]) -> Result<String, String> {
    let out = std::process::Command::new(system_tool("icacls.exe"))
        .arg(path)
        .args(args)
        .output()
        .map_err(|e| format!("icacls: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        return Err(format!("icacls: {}", text.trim()));
    }
    Ok(text)
}

/// Inheritance off, one entry for the current user (`rights` as icacls writes them).
///
/// `/inheritance:r` leaves explicit entries of other accounts. A new folder can have them: below a
/// folder without the auto-inherit flag Windows copies the entries as explicit ones
/// (LoHuWiKa#342). `/reset` turns them into inherited ones, then they go too.
#[cfg(windows)]
fn restrict(path: &Path, rights: &str) -> Result<(), String> {
    let only_user = [
        "/inheritance:r".into(),
        "/grant:r".into(),
        format!("*{}:{rights}", current_sid()?),
    ];
    icacls(path, &only_user)?;
    if one_entry(&icacls(path, &[])?).is_ok() {
        return Ok(());
    }
    icacls(path, &["/reset".into()])?;
    icacls(path, &only_user)?;
    one_entry(&icacls(path, &[])?)
}

/// Read back: exactly one access entry in the listing of `icacls`.
#[cfg(any(windows, test))]
fn one_entry(listing: &str) -> Result<(), String> {
    match listing.matches(":(").count() {
        1 => Ok(()),
        n => Err(format!("{n} access entries instead of 1")),
    }
}

#[cfg(windows)]
fn protect(path: &Path) -> Result<(), String> {
    restrict(path, "(R,W,D)").map_err(|m| format!("cannot protect {}: {m}", path.display()))
}

#[cfg(windows)]
fn check_private(_path: &Path) -> Result<(), String> {
    // `protect` read the entries back before the value was written.
    Ok(())
}

#[cfg(windows)]
fn secure_dir(dir: &Path) -> Result<(), String> {
    restrict(dir, "(OI)(CI)F").map_err(|m| format!("unsafe state folder {}: {m}", dir.display()))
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
    /// Create the folder, or take an existing one, and check it: a real folder of the
    /// current user that nobody else can enter (Unix: an own folder with wider rights is set
    /// to 0700; Windows: inheritance removed, only the current user).
    ///
    /// # Errors
    /// See [`create_private_dir`]; `unsafe state folder <dir>: <reason>`.
    pub fn create(dir: PathBuf) -> Result<Self, String> {
        create_private_dir(&dir)?;
        secure_dir(&dir)?;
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

    /// Listings of the GitHub runner (LoHuWiKa#342).
    #[test]
    fn only_one_access_entry_is_accepted() {
        let end = "\n\nSuccessfully processed 1 files; Failed processing 0 files\r\n";
        let user = r"C:\Users\RUNNER~1\tok runnervm\runneradmin:(R,W,D)";
        assert_eq!(one_entry(&format!("{user}{end}")), Ok(()));
        let three = r"C:\Users\RUNNER~1\state NT AUTHORITY\SYSTEM:(OI)(CI)(F)
            BUILTIN\Administrators:(OI)(CI)(F)
            runnervm\runneradmin:(OI)(CI)(F)";
        let refused = |n| Err(format!("{n} access entries instead of 1"));
        assert_eq!(one_entry(&format!("{three}{end}")), refused(3));
        assert_eq!(one_entry(end), refused(0));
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

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod dir_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn open_own_folder_is_closed_and_a_link_is_refused() {
        let d = std::env::temp_dir().join(format!("lohuwika-mcp-dir-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::set_permissions(&d, fs::Permissions::from_mode(0o777)).unwrap();
        StateDir::create(d.clone()).unwrap();
        assert_eq!(
            fs::metadata(&d).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let link = d.with_extension("link");
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(&d, &link).unwrap();
        assert_eq!(
            StateDir::create(link.clone()).unwrap_err(),
            format!("unsafe state folder {}: it is a link", link.display())
        );
        fs::remove_file(&link).unwrap();
        fs::remove_dir_all(&d).unwrap();
    }
}

#[cfg(all(test, windows))]
#[allow(clippy::unwrap_used)]
mod acl_tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lohuwika-mcp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// LoHuWiKa#342: explicit entries of other accounts (Everyone, SYSTEM) are removed.
    #[test]
    fn explicit_entries_of_others_are_removed() {
        let d = folder("acl");
        let others = ["/grant", "*S-1-1-0:(OI)(CI)F", "*S-1-5-18:(OI)(CI)F"].map(String::from);
        icacls(&d, &others).unwrap();
        assert!(one_entry(&icacls(&d, &[]).unwrap()).is_err());
        let mut state = StateDir::create(d.clone()).unwrap();
        let file = state.write("tok", "x").unwrap();
        for path in [&d, &file] {
            assert_eq!(one_entry(&icacls(path, &[]).unwrap()), Ok(()));
            // The entry left is the one of the current user.
            let sid = format!("*{}", current_sid().unwrap());
            let found = icacls(path, &["/findsid".into(), sid]).unwrap();
            assert!(found.contains(&*path.to_string_lossy()), "{found}");
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), "x");
        fs::remove_dir_all(&d).unwrap();
    }

    /// Entries that cannot be changed: here the folder does not exist.
    #[test]
    fn a_folder_that_cannot_be_protected_is_refused() {
        let d = folder("acl-gone");
        fs::remove_dir_all(&d).unwrap();
        let e = secure_dir(&d).unwrap_err();
        let start = format!("unsafe state folder {}: icacls: ", d.display());
        assert!(e.starts_with(&start), "{e}");
    }
}
