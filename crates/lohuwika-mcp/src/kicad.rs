// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! KiCad IPC API client (KiCad 10): socket discovery, envelope, `Ping`, `GetVersion`, fork
//! info. Talks to KiCad only over its socket; no KiCad code is linked.
//!
//! Envelope (`api/proto/common/envelope.proto` of KiCad 10.0.8):
//! `ApiRequest { ApiRequestHeader header = 1 { kicad_token = 1; client_name = 2 };
//! google.protobuf.Any message = 2 }` and `ApiResponse { header = 1 { kicad_token = 1 };
//! ApiResponseStatus status = 2 { status = 1; error_message = 2 }; Any message = 3 }`.

use crate::nng::{self, IpcError};
use crate::proto::{self, ProtoError, Writer};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Time limit of one KiCad request (LoHuWiKa#021).
pub const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// Supported KiCad major version.
pub const SUPPORTED_MAJOR: u32 = 10;
/// Supported range as shown to the user.
pub const SUPPORTED_RANGE: &str = "10.x";
/// Prefix of `google.protobuf.Any` type URLs.
pub const TYPE_URL_PREFIX: &str = "type.googleapis.com/";
/// Message name of the fork info request (eda#005, assumed until that ticket defines it).
pub const FORK_INFO_REQUEST: &str = "kiapi.common.commands.GetLoHuWiKaEdaInfo";

/// Text when no KiCad API answers.
pub const NOT_RUNNING: &str = "KiCad is not running or its API is disabled";
/// Text when KiCad closes the connection during a request.
pub const CLOSED: &str = "KiCad closed during the request";

/// Text when the given socket belongs to a program of another user (LoHuWiKa#351).
pub const FOREIGN: &str = "the KiCad socket belongs to a program of another user; nothing was sent";

/// `ApiStatusCode` of KiCad.
#[must_use]
pub fn status_name(code: u64) -> &'static str {
    match code {
        1 => "AS_OK",
        2 => "AS_TIMEOUT",
        3 => "AS_BAD_REQUEST",
        4 => "AS_NOT_READY",
        5 => "AS_UNHANDLED",
        6 => "AS_TOKEN_MISMATCH",
        7 => "AS_BUSY",
        8 => "AS_UNIMPLEMENTED",
        _ => "AS_UNKNOWN",
    }
}

/// `AS_OK`.
pub const AS_OK: u64 = 1;
/// `AS_UNHANDLED`.
pub const AS_UNHANDLED: u64 = 5;

/// Failure of a KiCad request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KicadError {
    /// No KiCad API socket answers.
    NotRunning,
    /// KiCad closed the connection during the request.
    Closed,
    /// No answer within the time limit (seconds).
    Timeout(u64),
    /// KiCad answered with a status other than `AS_OK`.
    Status {
        /// `ApiStatusCode` value.
        code: u64,
        /// KiCad's error text, unchanged.
        message: String,
    },
    /// The answer cannot be read.
    Protocol(String),
}

impl std::fmt::Display for KicadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotRunning => f.write_str(NOT_RUNNING),
            Self::Closed => f.write_str(CLOSED),
            Self::Timeout(s) => write!(f, "KiCad did not answer within {s} s"),
            Self::Status { code, message } if message.is_empty() => {
                write!(f, "KiCad answered {}", status_name(*code))
            }
            Self::Status { message, .. } => f.write_str(message),
            Self::Protocol(m) => write!(f, "unexpected answer from KiCad: {m}"),
        }
    }
}

impl From<ProtoError> for KicadError {
    fn from(e: ProtoError) -> Self {
        Self::Protocol(e.to_string())
    }
}

/// Encode an `ApiRequest` with the inner message `type_name` (full protobuf name).
#[must_use]
pub fn encode_request(token: &str, client_name: &str, type_name: &str, inner: &[u8]) -> Vec<u8> {
    let mut header = Writer::new();
    header.string(1, token);
    header.string(2, client_name);
    let mut req = Writer::new();
    req.message(1, &header);
    req.message(2, &crate::board::any(type_name, inner));
    req.into_bytes()
}

/// A decoded `ApiResponse`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// `header.kicad_token`.
    pub token: String,
    /// `status.status`.
    pub status: u64,
    /// `status.error_message`.
    pub error_message: String,
    /// Full protobuf name of the inner message, without the type URL prefix.
    pub type_name: String,
    /// Encoded inner message.
    pub value: Vec<u8>,
}

/// Decode an `ApiResponse`.
///
/// # Errors
/// [`ProtoError`] for data that is not an `ApiResponse`.
pub fn decode_response(data: &[u8]) -> Result<Response, ProtoError> {
    let f = proto::fields(data)?;
    let token = match proto::get_bytes(&f, 1)? {
        Some(h) => proto::get_string(&proto::fields(h)?, 1)?,
        None => String::new(),
    };
    let (status, error_message) = match proto::get_bytes(&f, 2)? {
        Some(s) => {
            let s = proto::fields(s)?;
            (proto::get_uint(&s, 1)?, proto::get_string(&s, 2)?)
        }
        None => (0, String::new()),
    };
    let (type_url, value) = match proto::get_bytes(&f, 3)? {
        Some(a) => {
            let a = proto::fields(a)?;
            (
                proto::get_string(&a, 1)?,
                proto::get_bytes(&a, 2)?.unwrap_or_default().to_vec(),
            )
        }
        None => (String::new(), Vec::new()),
    };
    let type_name = type_url
        .rsplit_once('/')
        .map_or(type_url.as_str(), |(_, n)| n)
        .to_owned();
    Ok(Response {
        token,
        status,
        error_message,
        type_name,
        value,
    })
}

/// `kiapi.common.types.KiCadVersion`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KicadVersion {
    /// Major.
    pub major: u32,
    /// Minor.
    pub minor: u32,
    /// Patch.
    pub patch: u32,
    /// Full identifier string.
    pub full: String,
}

impl KicadVersion {
    /// `major.minor.patch`.
    #[must_use]
    pub fn short(&self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }
}

fn u32_field(f: &[(u32, proto::Field<'_>)], n: u32) -> Result<u32, ProtoError> {
    u32::try_from(proto::get_uint(f, n)?).map_err(|_| ProtoError(format!("field {n} too large")))
}

/// Decode `GetVersionResponse { KiCadVersion version = 1 }`.
///
/// # Errors
/// [`ProtoError`].
pub fn decode_version(data: &[u8]) -> Result<KicadVersion, ProtoError> {
    let f = proto::fields(data)?;
    let v = proto::get_bytes(&f, 1)?.unwrap_or_default();
    let v = proto::fields(v)?;
    Ok(KicadVersion {
        major: u32_field(&v, 1)?,
        minor: u32_field(&v, 2)?,
        patch: u32_field(&v, 3)?,
        full: proto::get_string(&v, 4)?,
    })
}

/// Answer of the fork to `GetLoHuWiKaEdaInfo` (eda#005 R1, R2; field numbers assumed:
/// `name = 1`, `version = 2`, `kicad_version = 3`, `event_protocol = 4`,
/// `repeated ipc_extensions = 5`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForkInfo {
    /// `lohuwika-eda`.
    pub name: String,
    /// SemVer of the fork.
    pub version: String,
    /// KiCad version the fork is based on.
    pub kicad_version: String,
    /// Event protocol version.
    pub event_protocol: u64,
    /// IPC extensions of the fork, used as feature names.
    pub ipc_extensions: Vec<String>,
}

/// Decode the fork info message.
///
/// # Errors
/// [`ProtoError`].
pub fn decode_fork_info(data: &[u8]) -> Result<ForkInfo, ProtoError> {
    let f = proto::fields(data)?;
    Ok(ForkInfo {
        name: proto::get_string(&f, 1)?,
        version: proto::get_string(&f, 2)?,
        kicad_version: proto::get_string(&f, 3)?,
        event_protocol: proto::get_uint(&f, 4)?,
        ipc_extensions: proto::get_strings(&f, 5)?,
    })
}

/// Which editor answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edition {
    /// Unmodified KiCad (`GetLoHuWiKaEdaInfo` gave `AS_UNHANDLED`).
    Plain,
    /// The fork lohuwika-eda.
    Fork(ForkInfo),
    /// The fork check failed; text says why.
    Unknown(String),
}

/// Result of the KiCad check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KicadStatus {
    /// Supported KiCad answers.
    Ok {
        /// Version from `GetVersion`.
        version: KicadVersion,
        /// Plain KiCad or fork.
        edition: Edition,
    },
    /// No KiCad API answers.
    NotRunning,
    /// KiCad answers with a version outside [`SUPPORTED_RANGE`].
    Unsupported(KicadVersion),
    /// Another failure.
    Error(KicadError),
}

/// `unsupported KiCad API version <v>; supported: KiCad 10.x`.
#[must_use]
pub fn unsupported_text(v: &KicadVersion) -> String {
    format!(
        "unsupported KiCad API version {}; supported: KiCad {SUPPORTED_RANGE}",
        v.short()
    )
}

impl KicadStatus {
    /// Short text for `get_status` and the start log.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Ok { version, edition } => match edition {
                Edition::Plain => format!("KiCad {} (unmodified KiCad)", version.short()),
                Edition::Fork(f) => {
                    format!("KiCad {} (lohuwika-eda {})", version.short(), f.version)
                }
                Edition::Unknown(why) => {
                    format!("KiCad {} (fork check failed: {why})", version.short())
                }
            },
            Self::NotRunning => NOT_RUNNING.to_owned(),
            Self::Unsupported(v) => unsupported_text(v),
            Self::Error(e) => e.to_string(),
        }
    }

    /// Features usable through this KiCad.
    #[must_use]
    pub fn features(&self) -> Vec<String> {
        match self {
            Self::Ok { edition, .. } => {
                let mut f = vec!["pcb_read".to_owned(), "pcb_edit".to_owned()];
                if let Edition::Fork(info) = edition {
                    for e in &info.ipc_extensions {
                        if !f.contains(e) {
                            f.push(e.clone());
                        }
                    }
                }
                f
            }
            _ => Vec::new(),
        }
    }
}

/// Where and how to reach KiCad. `Debug` hides the token.
#[derive(Clone)]
pub struct KicadClient {
    /// Socket given by `--kicad-socket` or `KICAD_API_SOCKET`; `None`: search.
    pub socket: Option<PathBuf>,
    /// `KICAD_API_TOKEN`, sent in every request; empty: none.
    pub token: String,
    /// `client_name` of the requests.
    pub client_name: String,
    /// Time limit per request.
    pub timeout: Duration,
}

impl std::fmt::Debug for KicadClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KicadClient")
            .field("socket", &self.socket)
            .field(
                "token",
                &if self.token.is_empty() {
                    ""
                } else {
                    "<hidden>"
                },
            )
            .field("client_name", &self.client_name)
            .field("timeout", &self.timeout)
            .finish()
    }
}

/// Strip an `ipc://` prefix.
#[must_use]
pub fn socket_path(text: &str) -> PathBuf {
    PathBuf::from(text.strip_prefix("ipc://").unwrap_or(text))
}

impl KicadClient {
    /// Client from the environment: `KICAD_API_SOCKET`, `KICAD_API_TOKEN`; `socket` wins
    /// over the environment.
    #[must_use]
    pub fn from_env(socket: Option<&str>) -> Self {
        let env_socket = std::env::var("KICAD_API_SOCKET")
            .ok()
            .filter(|s| !s.is_empty());
        Self {
            socket: socket.or(env_socket.as_deref()).map(socket_path),
            token: std::env::var("KICAD_API_TOKEN").unwrap_or_default(),
            client_name: format!("lohuwika-mcp-{}", std::process::id()),
            timeout: CALL_TIMEOUT,
        }
    }

    /// Socket paths to try, in order. KiCad 10 listens on `<temp>/kicad/api.sock`
    /// (`/tmp/kicad` on macOS), or on `api-<pid>.sock` when that name is taken.
    #[must_use]
    pub fn candidates(&self) -> Vec<PathBuf> {
        if let Some(s) = &self.socket {
            return vec![s.clone()];
        }
        let mut dirs = vec![std::env::temp_dir().join("kicad")];
        if cfg!(unix) && !dirs.contains(&PathBuf::from("/tmp/kicad")) {
            dirs.push(PathBuf::from("/tmp/kicad"));
        }
        let mut out = Vec::new();
        for d in dirs {
            out.push(d.join("api.sock"));
            out.extend(pid_sockets(&d));
        }
        // The shared temporary folder is writable for everyone: sockets of other users are
        // left out here. What counts is the check of [`nng::call`] on the connected socket.
        out.retain(|p| own_socket(p));
        out
    }

    /// One request; returns the decoded response with status `AS_OK`.
    ///
    /// # Errors
    /// [`KicadError`]; a status other than `AS_OK` is [`KicadError::Status`].
    pub fn request(&self, type_name: &str, inner: &[u8]) -> Result<Response, KicadError> {
        let body = encode_request(&self.token, &self.client_name, type_name, inner);
        for path in self.candidates() {
            match nng::call(&path, &body, self.timeout) {
                Err(IpcError::NotListening) => {}
                // In the search another candidate can be KiCad.
                Err(IpcError::Foreign) if self.socket.is_none() => {}
                Err(IpcError::Foreign) => return Err(KicadError::Protocol(FOREIGN.to_owned())),
                Err(IpcError::Closed) => return Err(KicadError::Closed),
                Err(IpcError::Timeout) => {
                    return Err(KicadError::Timeout(self.timeout.as_secs()));
                }
                Err(IpcError::Protocol(m) | IpcError::Io(m)) => {
                    return Err(KicadError::Protocol(m));
                }
                Ok(reply) => {
                    let r = decode_response(&reply)?;
                    if r.status != AS_OK {
                        return Err(KicadError::Status {
                            code: r.status,
                            message: r.error_message,
                        });
                    }
                    return Ok(r);
                }
            }
        }
        Err(KicadError::NotRunning)
    }

    /// Does a KiCad listen? Connects without a request: a KiCad that quits is not disturbed.
    #[must_use]
    pub fn listening(&self) -> bool {
        self.candidates().iter().any(|p| nng::listening(p))
    }

    /// `Ping`.
    ///
    /// # Errors
    /// [`KicadError`].
    pub fn ping(&self) -> Result<(), KicadError> {
        self.request("kiapi.common.commands.Ping", &[]).map(|_| ())
    }

    /// `GetVersion`.
    ///
    /// # Errors
    /// [`KicadError`].
    pub fn version(&self) -> Result<KicadVersion, KicadError> {
        let r = self.request("kiapi.common.commands.GetVersion", &[])?;
        Ok(decode_version(&r.value)?)
    }

    /// `GetLoHuWiKaEdaInfo`; `AS_UNHANDLED` means unmodified KiCad.
    #[must_use]
    pub fn edition(&self) -> Edition {
        match self.request(FORK_INFO_REQUEST, &[]) {
            Ok(r) => match decode_fork_info(&r.value) {
                Ok(i) => Edition::Fork(i),
                Err(e) => Edition::Unknown(e.to_string()),
            },
            Err(KicadError::Status { code, .. }) if code == AS_UNHANDLED => Edition::Plain,
            Err(e) => Edition::Unknown(e.to_string()),
        }
    }

    /// Full check: `Ping`, `GetVersion`, version range, fork info.
    #[must_use]
    pub fn status(&self) -> KicadStatus {
        if let Err(e) = self.ping() {
            return status_of_error(e);
        }
        let version = match self.version() {
            Ok(v) => v,
            Err(e) => return status_of_error(e),
        };
        if version.major != SUPPORTED_MAJOR {
            return KicadStatus::Unsupported(version);
        }
        KicadStatus::Ok {
            version,
            edition: self.edition(),
        }
    }
}

fn status_of_error(e: KicadError) -> KicadStatus {
    match e {
        KicadError::NotRunning => KicadStatus::NotRunning,
        e => KicadStatus::Error(e),
    }
}

/// The socket is missing (tried anyway, gives "not running") or belongs to the current user.
#[cfg(unix)]
fn own_socket(p: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(p).map_or(true, |m| m.uid() == nix::unistd::getuid().as_raw())
}

#[cfg(not(unix))]
fn own_socket(_p: &Path) -> bool {
    true
}

/// `api-<pid>.sock` files in `dir`, newest first.
#[cfg(unix)]
fn pid_sockets(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = rd
        .filter_map(Result::ok)
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.starts_with("api-") && n.ends_with(".sock")
        })
        .map(|e| {
            let t = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (t, e.path())
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    v.into_iter().map(|(_, p)| p).collect()
}

/// Windows: KiCad's pipes cannot be listed by name; only `api.sock` is tried.
#[cfg(not(unix))]
fn pid_sockets(_dir: &Path) -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn request_envelope() {
        let b = encode_request("tok", "me", "kiapi.common.commands.Ping", &[]);
        let f = proto::fields(&b).unwrap();
        let h = proto::fields(proto::get_bytes(&f, 1).unwrap().unwrap()).unwrap();
        assert_eq!(proto::get_string(&h, 1).unwrap(), "tok");
        assert_eq!(proto::get_string(&h, 2).unwrap(), "me");
        let a = proto::fields(proto::get_bytes(&f, 2).unwrap().unwrap()).unwrap();
        assert_eq!(
            proto::get_string(&a, 1).unwrap(),
            "type.googleapis.com/kiapi.common.commands.Ping"
        );
        assert_eq!(
            proto::get_bytes(&a, 2).unwrap(),
            None,
            "empty inner message not written"
        );
    }

    #[test]
    fn status_texts() {
        let v = KicadVersion {
            major: 11,
            minor: 0,
            patch: 0,
            full: "11.0.0".into(),
        };
        assert_eq!(
            KicadStatus::Unsupported(v).message(),
            "unsupported KiCad API version 11.0.0; supported: KiCad 10.x"
        );
        assert_eq!(KicadStatus::NotRunning.message(), NOT_RUNNING);
        assert_eq!(
            KicadError::Status {
                code: 7,
                message: String::new()
            }
            .to_string(),
            "KiCad answered AS_BUSY"
        );
        assert_eq!(
            KicadError::Timeout(30).to_string(),
            "KiCad did not answer within 30 s"
        );
        assert_eq!(status_name(99), "AS_UNKNOWN");
    }

    #[test]
    fn socket_override_and_prefix() {
        let c = KicadClient {
            socket: Some(socket_path("ipc:///x/kicad/api.sock")),
            token: String::new(),
            client_name: "t".into(),
            timeout: CALL_TIMEOUT,
        };
        assert_eq!(c.candidates(), vec![PathBuf::from("/x/kicad/api.sock")]);
        assert_eq!(CALL_TIMEOUT, Duration::from_secs(30));
    }

    #[test]
    fn debug_hides_the_token() {
        let c = KicadClient {
            socket: None,
            token: "kicad-secret".into(),
            client_name: "t".into(),
            timeout: CALL_TIMEOUT,
        };
        let d = format!("{c:?}");
        assert!(!d.contains("kicad-secret") && d.contains("<hidden>"), "{d}");
    }

    #[cfg(unix)]
    #[test]
    fn sockets_of_other_users_are_skipped() {
        use std::os::unix::fs::MetadataExt;
        let mine = std::env::temp_dir().join(format!("lohuwika-mcp-own-{}", std::process::id()));
        std::fs::write(&mine, "").unwrap();
        assert!(own_socket(&mine));
        assert!(own_socket(Path::new("/no/such/socket")));
        std::fs::remove_file(&mine).unwrap();
        let root_file = Path::new("/etc/passwd");
        if nix::unistd::getuid().as_raw() != 0 && root_file.metadata().unwrap().uid() == 0 {
            assert!(!own_socket(root_file));
        }
    }
}
