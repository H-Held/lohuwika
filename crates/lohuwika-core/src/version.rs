// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Port of `core/version.hpp` (C++ namespace `lohuwika::core`), plus the version numbers
//! other components compare (LoHuWiKa#020, `docs/api/VERSION.md`, `docs/VERSIONING.md`).

use std::fmt;

/// Version of this build: `[workspace.package] version` of `Cargo.toml`, the only
/// version source (LoHuWiKa#115). `-dev` on `dev`, dropped by a release.
pub const PACKAGE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Version string of the engine: [`PACKAGE_VERSION`].
///
/// ```
/// assert_eq!(lohuwika_core::version::version(), env!("CARGO_PKG_VERSION"));
/// ```
#[must_use]
pub fn version() -> &'static str {
    PACKAGE_VERSION
}

/// API version `MAJOR.MINOR` of the C ABI and the JSON-RPC API. The only definition;
/// the README compatibility table shows the same value.
pub const API_VERSION: &str = "0.1";

/// Highest co-simulation protocol version (SIL-00) supported; `0` while SIL-00 has no
/// code in LoHuWiKa.
pub const PROTOCOL_VERSION: u32 = 0;

/// Library format version `MAJOR.MINOR` the library validator reads.
pub const LIBRARY_FORMAT: &str = "0.2";

/// JSON-RPC error code of an incompatible API version (server range -32000 to -32099).
pub const RPC_INCOMPATIBLE: i32 = -32010;

/// Version numbers of this LoHuWiKa build: output of `lohuwika --version --json` and of the
/// JSON-RPC method `lohuwika.version`.
///
/// ```
/// let v = lohuwika_core::version::VersionInfo::current();
/// assert_eq!(v.name, "lohuwika");
/// assert_eq!(v.api, lohuwika_core::version::API_VERSION);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionInfo {
    /// Program name, `lohuwika`.
    pub name: &'static str,
    /// SemVer from `Cargo.toml`.
    pub version: &'static str,
    /// API version `MAJOR.MINOR`.
    pub api: &'static str,
    /// Highest SIL-00 protocol version.
    pub protocol: u32,
    /// Library format version `MAJOR.MINOR`.
    pub library_format: &'static str,
}

impl VersionInfo {
    /// The numbers of this build.
    #[must_use]
    pub fn current() -> Self {
        Self {
            name: "lohuwika",
            version: PACKAGE_VERSION,
            api: API_VERSION,
            protocol: PROTOCOL_VERSION,
            library_format: LIBRARY_FORMAT,
        }
    }
}

/// Why [`check_compat`] refused a client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompatError {
    /// A version text is not `MAJOR.MINOR.PATCH` (client version) or `MAJOR.MINOR`
    /// (expected API).
    InvalidVersion(String),
    /// The client needs another API than this LoHuWiKa has.
    Incompatible {
        /// Client name, e.g. `lohuwika-eda`.
        client: String,
        /// Client version.
        client_version: String,
        /// API the client expects.
        expected_api: String,
        /// API of this LoHuWiKa.
        api: String,
        /// Version of this LoHuWiKa.
        version: String,
    },
}

impl fmt::Display for CompatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidVersion(text) => write!(f, "invalid version '{text}'"),
            Self::Incompatible {
                client,
                client_version,
                expected_api,
                api,
                version,
            } => write!(
                f,
                "incompatible versions: {client} {client_version} needs LoHuWiKa api \
                 {expected_api}, found api {api} (LoHuWiKa {version}). Update LoHuWiKa or {client}."
            ),
        }
    }
}

impl std::error::Error for CompatError {}

/// Check that a client which expects API `expected_api` (`MAJOR.MINOR`) can work with
/// this LoHuWiKa. Compatible: equal MAJOR and own MINOR >= expected MINOR; while MAJOR is
/// `0`, MINOR must be equal (before 1.0 a MINOR increase may break).
///
/// # Errors
/// [`CompatError::InvalidVersion`] when `client_version` is not SemVer or
/// `expected_api` is not `MAJOR.MINOR`; [`CompatError::Incompatible`] otherwise.
///
/// ```
/// use lohuwika_core::version::{check_compat, API_VERSION};
/// assert!(check_compat("lohuwika-eda", "0.1.0", API_VERSION).is_ok());
/// assert_eq!(
///     check_compat("x", "abc", "0.1").unwrap_err().to_string(),
///     "invalid version 'abc'"
/// );
/// ```
pub fn check_compat(
    client_name: &str,
    client_version: &str,
    expected_api: &str,
) -> Result<(), CompatError> {
    check_against(
        API_VERSION,
        PACKAGE_VERSION,
        client_name,
        client_version,
        expected_api,
    )
}

/// [`check_compat`] against another LoHuWiKa: its `api` and `version`, for example the
/// fields of `lohuwika --version --json` of an installed binary (`lohuwika-mcp`,
/// LoHuWiKa#021). Same rule and texts as [`check_compat`].
///
/// # Errors
/// As [`check_compat`]; also [`CompatError::InvalidVersion`] when `api` is not `MAJOR.MINOR`.
///
/// ```
/// use lohuwika_core::version::check_against;
/// assert!(check_against("0.1", "0.1.0", "lohuwika-mcp", "0.1.0", "0.1").is_ok());
/// assert_eq!(
///     check_against("9.0", "9.0.0", "lohuwika-mcp", "0.1.0", "0.1").unwrap_err().to_string(),
///     "incompatible versions: lohuwika-mcp 0.1.0 needs LoHuWiKa api 0.1, found api 9.0 \
///      (LoHuWiKa 9.0.0). Update LoHuWiKa or lohuwika-mcp."
/// );
/// ```
pub fn check_against(
    api: &str,
    version: &str,
    client_name: &str,
    client_version: &str,
    expected_api: &str,
) -> Result<(), CompatError> {
    if !is_semver(client_version) {
        return Err(CompatError::InvalidVersion(client_version.to_owned()));
    }
    let Some((want_major, want_minor)) = major_minor(expected_api) else {
        return Err(CompatError::InvalidVersion(expected_api.to_owned()));
    };
    let Some((major, minor)) = major_minor(api) else {
        return Err(CompatError::InvalidVersion(api.to_owned()));
    };
    let ok = major == want_major
        && if major == 0 {
            minor == want_minor
        } else {
            minor >= want_minor
        };
    if ok {
        return Ok(());
    }
    Err(CompatError::Incompatible {
        client: client_name.to_owned(),
        client_version: client_version.to_owned(),
        expected_api: expected_api.to_owned(),
        api: api.to_owned(),
        version: version.to_owned(),
    })
}

/// A decimal number without sign, as in SemVer.
fn number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// `MAJOR.MINOR`.
fn major_minor(text: &str) -> Option<(u64, u64)> {
    let (major, minor) = text.split_once('.')?;
    Some((number(major)?, number(minor)?))
}

/// `MAJOR.MINOR.PATCH`, optionally followed by a non-empty `-pre` and/or `+build` part.
fn is_semver(text: &str) -> bool {
    let (core, build) = match text.split_once('+') {
        Some((c, b)) => (c, Some(b)),
        None => (text, None),
    };
    let (core, pre) = match core.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (core, None),
    };
    let mut parts = core.split('.');
    let three = (0..3).all(|_| parts.next().and_then(number).is_some());
    three && parts.next().is_none() && pre != Some("") && build != Some("")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(r: Result<(), CompatError>) -> String {
        r.expect_err("incompatible").to_string()
    }

    #[test]
    fn c5_same_api_is_compatible() {
        assert_eq!(
            check_against("0.1", "0.1.0", "lohuwika-eda", "0.1.0", "0.1"),
            Ok(())
        );
        assert_eq!(check_compat("lohuwika-eda", "0.1.0", API_VERSION), Ok(()));
    }

    #[test]
    fn c6_other_major_names_both_versions() {
        assert_eq!(
            text(check_against(
                "1.0",
                "1.0.0",
                "lohuwika-eda",
                "0.1.0",
                "0.1"
            )),
            "incompatible versions: lohuwika-eda 0.1.0 needs LoHuWiKa api 0.1, found api 1.0 \
             (LoHuWiKa 1.0.0). Update LoHuWiKa or lohuwika-eda."
        );
        assert_eq!(
            text(check_compat("lohuwika-eda", "0.1.0", "1.0")),
            format!(
                "incompatible versions: lohuwika-eda 0.1.0 needs LoHuWiKa api 1.0, found api \
                 {API_VERSION} (LoHuWiKa {PACKAGE_VERSION}). Update LoHuWiKa or lohuwika-eda."
            )
        );
    }

    #[test]
    fn c7_invalid_versions() {
        for bad in [
            "abc", "", "1.2", "1.2.3.4", "1.x.3", "-1.2.3", "1.2.3-", "1.2.3+", "1..3",
        ] {
            assert_eq!(
                text(check_compat("x", bad, "0.1")),
                format!("invalid version '{bad}'"),
                "{bad}"
            );
        }
        for bad in ["0", "0.1.0", "a.b", "", "0.", ".1", "+1.2"] {
            assert_eq!(
                text(check_compat("x", "0.1.0", bad)),
                format!("invalid version '{bad}'"),
                "{bad}"
            );
        }
    }

    #[test]
    fn valid_semver_forms() {
        for good in [
            "0.1.0",
            "10.20.30",
            "1.2.3-dev",
            "1.2.3-rc.1+abc",
            "1.2.3+build",
        ] {
            assert!(is_semver(good), "{good}");
        }
    }

    #[test]
    fn c7b_minor_rules() {
        // MAJOR 0: MINOR must be equal, both ways.
        let e = text(check_against("0.2", "0.2.0", "c", "1.0.0", "0.1"));
        assert_eq!(
            e,
            "incompatible versions: c 1.0.0 needs LoHuWiKa api 0.1, found api 0.2 (LoHuWiKa 0.2.0). \
             Update LoHuWiKa or c."
        );
        assert!(check_against("0.1", "0.1.0", "c", "1.0.0", "0.2").is_err());
        // MAJOR 1: own MINOR below the expected one.
        let e = text(check_against("1.3", "1.3.0", "c", "1.0.0", "1.4"));
        assert_eq!(
            e,
            "incompatible versions: c 1.0.0 needs LoHuWiKa api 1.4, found api 1.3 (LoHuWiKa 1.3.0). \
             Update LoHuWiKa or c."
        );
    }

    #[test]
    fn c7c_higher_minor_is_compatible_from_major_1() {
        assert_eq!(check_against("1.3", "1.3.0", "c", "1.0.0", "1.2"), Ok(()));
        assert_eq!(check_against("1.3", "1.3.0", "c", "1.0.0", "1.3"), Ok(()));
        assert!(check_against("2.0", "2.0.0", "c", "1.0.0", "1.3").is_err());
    }

    /// TC-070-1: library format 0.2 (LoHuWiKa#070 R1).
    #[test]
    fn current_info_uses_the_constants() {
        let v = VersionInfo::current();
        assert_eq!(
            (v.name, v.version, v.api, v.protocol, v.library_format),
            ("lohuwika", PACKAGE_VERSION, API_VERSION, 0, "0.2")
        );
        assert_eq!(RPC_INCOMPATIBLE, -32010);
    }
}
