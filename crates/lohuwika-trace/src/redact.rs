// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Redaction of secrets and home paths before anything reaches a trace file (R3).

use serde_json::{Map, Value};

/// Replacement text for a secret.
pub const REDACTED: &str = "<redacted>";

/// Key names whose values are always secret (compared in lower case).
const SECRET_KEYS: [&str; 8] = [
    "token",
    "password",
    "secret",
    "key",
    "authorization",
    "apikey",
    "passwd",
    "credentials",
];

/// Key suffixes after `_` or `-` that mark a secret, e.g. `api_key`, `client-secret`.
const SECRET_SUFFIXES: [&str; 4] = ["token", "password", "secret", "key"];

/// Prefixes of strings that are credentials themselves (HTTP auth schemes, common token
/// forms), compared without case.
const SECRET_PREFIXES: [&str; 9] = [
    "authorization",
    "bearer ",
    "basic ",
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "github_pat_",
    "sk-",
];

/// Whether a value under `key` must be redacted.
pub fn is_secret_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    if SECRET_KEYS.contains(&k.as_str()) {
        return true;
    }
    SECRET_SUFFIXES.iter().any(|s| {
        k.len() > s.len() + 1
            && k.ends_with(s)
            && matches!(k.as_bytes()[k.len() - s.len() - 1], b'_' | b'-')
    })
}

/// Whether a string value is a credential (see [`SECRET_PREFIXES`]).
fn is_secret_text(text: &str) -> bool {
    let t = text.trim_start().as_bytes();
    SECRET_PREFIXES.iter().any(|p| {
        t.get(..p.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(p.as_bytes()))
    })
}

/// Redacts secrets and shortens home paths to `~/...`.
#[derive(Clone, Debug, Default)]
pub struct Redactor {
    /// Home directory without trailing separator; `None`: no path shortening.
    home: Option<String>,
}

impl Redactor {
    /// Redactor for this home directory. An empty or root home shortens nothing.
    pub fn new(home: Option<&str>) -> Self {
        let home = home
            .map(|h| h.trim_end_matches(['/', '\\']).to_owned())
            .filter(|h| !h.is_empty());
        Self { home }
    }

    /// Redacted copy of a JSON value.
    pub fn value(&self, v: &Value) -> Value {
        match v {
            Value::String(s) => Value::String(self.text(s)),
            Value::Array(items) => Value::Array(items.iter().map(|i| self.value(i)).collect()),
            Value::Object(map) => {
                let mut out = Map::new();
                for (k, item) in map {
                    let item = if is_secret_key(k) {
                        Value::String(REDACTED.to_owned())
                    } else {
                        self.value(item)
                    };
                    out.insert(k.clone(), item);
                }
                Value::Object(out)
            }
            other => other.clone(),
        }
    }

    /// Redacted copy of a text: credentials become [`REDACTED`], home paths `~/...`.
    pub fn text(&self, text: &str) -> String {
        if is_secret_text(text) {
            return REDACTED.to_owned();
        }
        match &self.home {
            Some(home) => shorten_home(text, home),
            None => text.to_owned(),
        }
    }
}

/// Replace `home` with `~` (a separator after it with `/`), but not inside a longer path
/// (`/tmp/home/al/x`) and not as the start of a longer name (`/home/alice`).
fn shorten_home(text: &str, home: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    while let Some(k) = text[done..].find(home) {
        let (pos, end) = (done + k, done + k + home.len());
        out.push_str(&text[done..pos]);
        done = end;
        let next = text[end..].chars().next();
        // Full stops belong to a name only if the name goes on after them (LoHuWiKa#249).
        let name = text[end..].trim_start_matches('.').chars().next();
        if continues_path(&text[..pos]) || name.is_some_and(is_name_char) {
            out.push_str(home);
        } else {
            out.push('~');
            if matches!(next, Some('/' | '\\')) {
                out.push('/');
                done += 1;
            }
        }
    }
    out.push_str(&text[done..]);
    out
}

/// Whether a path right after `before` continues a longer path.
fn continues_path(before: &str) -> bool {
    if ["file://", r"\\?\"].iter().any(|p| before.ends_with(p)) {
        return false;
    }
    let inside = |s: &str| {
        s.chars()
            .next_back()
            .is_some_and(|c| is_name_char(c) || matches!(c, '/' | '\\'))
    };
    // Compiler flags -I<path>, -L<path>.
    match ["-I", "-L"].iter().find_map(|f| before.strip_suffix(f)) {
        Some(flag_start) => inside(flag_start),
        None => inside(before),
    }
}

/// Character that belongs to a file name next to it.
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn secret_keys_and_values_are_redacted() {
        let r = Redactor::new(None);
        let v = r.value(&json!({
            "token": "abc123", "Password": "p", "api_key": "k", "client-secret": "s",
            "headers": {"Authorization": "x"}, "auth": "Bearer abc", "gh": "ghp_123",
            "list": [{"key": 1}],
        }));
        assert_eq!(
            v,
            json!({
                "token": REDACTED, "Password": REDACTED, "api_key": REDACTED,
                "client-secret": REDACTED, "headers": {"Authorization": REDACTED},
                "auth": REDACTED, "gh": REDACTED, "list": [{"key": REDACTED}],
            })
        );
    }

    #[test]
    fn ordinary_keys_and_values_stay() {
        let r = Redactor::new(None);
        let v = json!({"keyboard": "k", "monkey": 3, "tokens_est": 4, "path": "a/b", "n": null});
        assert_eq!(r.value(&v), v);
        assert!(!is_secret_key("_key"));
    }

    #[test]
    fn home_paths_become_tilde() {
        let r = Redactor::new(Some("/home/al/"));
        assert_eq!(r.text("/home/al/x"), "~/x");
        assert_eq!(
            r.text("cannot read '/home/al/a.cir'"),
            "cannot read '~/a.cir'"
        );
        assert_eq!(r.text("/home/al"), "~");
        let w = Redactor::new(Some("C:\\Users\\al"));
        assert_eq!(w.text("C:\\Users\\al\\p\\b.kicad_pcb"), "~/p\\b.kicad_pcb");
    }

    #[test]
    fn longer_names_and_other_paths_stay() {
        let r = Redactor::new(Some("/home/al"));
        assert_eq!(r.text("/home/alice/x"), "/home/alice/x");
        assert_eq!(r.text("/tmp/home/al2"), "/tmp/home/al2");
        assert_eq!(Redactor::new(Some("/")).text("/x"), "/x");
    }

    // LoHuWiKa#087 C1, C2, C5, C7: every prefix of the list, and a near miss of each.
    #[test]
    fn every_secret_prefix_is_redacted_and_a_near_miss_stays() {
        let cases = [
            (
                "authorization",
                "Authorization: Basic abc",
                "Authorisation: x",
            ),
            ("bearer ", "Bearer abc", "Bearer"),
            ("basic ", "BASIC abc", "basics abc"),
            ("ghp_", "ghp_123", "ghp-123"),
            ("gho_", "gho_123", "gho"),
            ("ghs_", "GHS_123", "ghs 123"),
            ("ghu_", "ghu_123", "ghua_123"),
            ("github_pat_", "github_pat_1", "github_path"),
            ("sk-", "sk-123", "sk"),
        ];
        assert_eq!(cases.map(|c| c.0), SECRET_PREFIXES);
        let r = Redactor::new(None);
        for (prefix, secret, near) in cases {
            assert_eq!(r.text(secret), REDACTED, "{prefix}");
            assert_eq!(r.text(&format!(" \t{secret}")), REDACTED, "{prefix}");
            assert_eq!(r.text(near), near, "{prefix}");
        }
        assert_eq!(r.text("authorization"), REDACTED, "without a value");
        assert_eq!(r.text("\u{e4}uthorization: x"), "\u{e4}uthorization: x");
    }

    // LoHuWiKa#087 C3, C6.
    #[test]
    fn home_is_shortened_after_any_other_character() {
        let r = Redactor::new(Some("/home/al"));
        for (text, want) in [
            ("cfg=/home/al/x", "cfg=~/x"),
            ("err\n/home/al/x", "err\n~/x"),
            ("err\t/home/al/x", "err\t~/x"),
            ("file:///home/al/x", "file://~/x"),
            ("-I/home/al/inc", "-I~/inc"),
            ("cc -L/home/al/lib -I/home/al/inc", "cc -L~/lib -I~/inc"),
            ("(/home/al)", "(~)"),
            ("/home/al\nnext", "~\nnext"),
            ("/home/al/a:/home/al/b", "~/a:~/b"),
        ] {
            assert_eq!(r.text(text), want, "{text:?}");
        }
        let w = Redactor::new(Some(r"C:\Users\al"));
        assert_eq!(w.text(r"\\?\C:\Users\al\x"), r"\\?\~/x");
    }

    // LoHuWiKa#249 C1, C2.
    #[test]
    fn home_before_a_full_stop_is_shortened() {
        let r = Redactor::new(Some("/home/al"));
        for (text, want) in [
            ("cannot open /home/al.", "cannot open ~."),
            ("in /home/al. Next", "in ~. Next"),
            ("(/home/al...)", "(~...)"),
            ("/home/al./x", "~./x"),
        ] {
            assert_eq!(r.text(text), want);
        }
        for text in [
            "/home/al.old/x",
            "/home/al..old",
            "/home/al.7",
            "/home/al.-",
        ] {
            assert_eq!(r.text(text), text);
        }
    }

    // LoHuWiKa#087 C4.
    #[test]
    fn home_inside_a_longer_path_stays() {
        let r = Redactor::new(Some("/home/al"));
        for text in [
            "/tmp/home/al/x",
            "/srv/home/al",
            "//home/al/x",
            "a-/home/al",
            "/x-I/home/al",
            "/tmp/home/al/home/al",
            "/home/al.old/x",
        ] {
            assert_eq!(r.text(text), text);
        }
        let w = Redactor::new(Some(r"C:\Users\al"));
        let text = r"D:\backup\C:\Users\al";
        assert_eq!(w.text(text), text);
    }
}
