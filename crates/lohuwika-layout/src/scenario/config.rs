// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Scenario file of `lohuwika layout scenario` (LoHuWiKa#039). Format: `docs/api/layout.md`.

use std::path::{Path, PathBuf};

use lohuwika_libformat::toml::{self, Table};

use crate::config::{invalid, number, only_keys, positive, req_str, str_list};
use crate::LayoutError;

/// `blown` in `[expect]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blown {
    None,
    All,
}

/// `[expect]`: what makes the scenario pass. Empty: only the physics checks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Expect {
    pub blown: Option<Blown>,
    /// Largest difference of a fuse current from their mean, relative.
    pub equal_within: Option<f64>,
    /// The fuse that blows first.
    pub first: Option<String>,
    /// The fuses blow in the order of their distance to the source.
    pub order_by_distance: bool,
}

/// A scenario file.
#[derive(Clone, Debug, PartialEq)]
pub struct Scenario {
    pub path: PathBuf,
    /// File name without its end.
    pub name: String,
    pub title: String,
    pub board: PathBuf,
    pub config: PathBuf,
    pub t_end: f64,
    /// Source pad, its current and its contact resistance.
    pub pad: String,
    pub current_a: f64,
    pub contact_ohm: f64,
    /// Library part of the fuses, relative to the scenario file.
    pub part: String,
    pub rating_a: f64,
    pub refs: Vec<String>,
    pub ambient_from_board: bool,
    pub expect: Expect,
}

fn flag(path: &Path, t: &Table, key: &str, default: bool) -> Result<bool, LayoutError> {
    t.get(key).map_or(Ok(default), |n| {
        n.as_bool().ok_or_else(|| {
            let what = format!("'{key}' must be true or false");
            invalid(path, n.span.start.line, &what)
        })
    })
}

impl Scenario {
    /// Read the scenario file `path`.
    pub fn read(path: &Path) -> Result<Self, LayoutError> {
        let text = std::fs::read(path).map_err(|e| {
            let what = format!("cannot read scenario '{}': {e}", path.display());
            LayoutError::input("E0705", what)
        })?;
        let text = String::from_utf8_lossy(&text);
        let root = toml::parse(&text).map_err(|e| invalid(path, e.pos.line, &e.message))?;
        only_keys(
            path,
            &root,
            &[
                "title", "board", "config", "t_end", "source", "fuses", "expect",
            ],
        )?;
        let section = |key: &str| -> Result<Option<&Table>, LayoutError> {
            let Some(n) = root.get(key) else {
                return Ok(None);
            };
            let line = n.span.start.line;
            let t = n.as_table();
            t.map(Some)
                .ok_or_else(|| invalid(path, line, &format!("'{key}' must be a table")))
        };
        let need = |key: &str| {
            section(key)?.ok_or_else(|| invalid(path, 1, &format!("[{key}] is missing")))
        };
        let above = |t: &Table, key: &str| -> Result<f64, LayoutError> {
            let line = t.span.start.line.max(1);
            positive(path, t, key, line)?
                .ok_or_else(|| invalid(path, line, &format!("'{key}' missing")))
        };
        let near = |name: String| path.parent().unwrap_or(Path::new("")).join(name);

        let source = need("source")?;
        only_keys(path, source, &["pad", "current_a", "contact_ohm"])?;
        let contact_ohm = number(path, source, "contact_ohm")?.unwrap_or(0.0);
        if contact_ohm < 0.0 {
            let line = source.span.start.line;
            return Err(invalid(path, line, "contact_ohm must be a number >= 0"));
        }
        let fuses = need("fuses")?;
        only_keys(
            path,
            fuses,
            &["part", "rating_a", "refs", "ambient_from_board"],
        )?;
        let line = fuses.span.start.line;
        let refs = str_list(path, fuses, "refs")?;
        if refs.is_empty() {
            return Err(invalid(path, line, "[fuses] needs 'refs'"));
        }
        if let Some(r) = refs
            .iter()
            .enumerate()
            .find(|(k, r)| refs[..*k].contains(r))
        {
            return Err(invalid(path, line, &format!("fuse '{}' given twice", r.1)));
        }
        let mut expect = Expect::default();
        if let Some(t) = section("expect")? {
            only_keys(
                path,
                t,
                &["blown", "equal_within", "first", "order_by_distance"],
            )?;
            let line = t.span.start.line;
            expect.blown = match t.get("blown").map(|n| n.as_str()) {
                None => None,
                Some(Some("none")) => Some(Blown::None),
                Some(Some("all")) => Some(Blown::All),
                Some(_) => return Err(invalid(path, line, "blown must be \"none\" or \"all\"")),
            };
            expect.equal_within = positive(path, t, "equal_within", line)?;
            if t.get("first").is_some() {
                let first = req_str(path, t, "first", line)?;
                if !refs.contains(&first) {
                    let what = format!("first: '{first}' is none of the fuses");
                    return Err(invalid(path, line, &what));
                }
                expect.first = Some(first);
            }
            expect.order_by_distance = flag(path, t, "order_by_distance", false)?;
        }
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        Ok(Scenario {
            path: path.to_owned(),
            title: match root.get("title") {
                Some(_) => req_str(path, &root, "title", 1)?,
                None => name.to_string(),
            },
            name: name.into_owned(),
            board: near(req_str(path, &root, "board", 1)?),
            config: near(req_str(path, &root, "config", 1)?),
            t_end: above(&root, "t_end")?,
            pad: req_str(path, source, "pad", source.span.start.line)?,
            current_a: above(source, "current_a")?,
            contact_ohm,
            part: req_str(path, fuses, "part", line)?,
            rating_a: number(path, fuses, "rating_a")?
                .ok_or_else(|| invalid(path, line, "'rating_a' missing"))?,
            refs,
            ambient_from_board: flag(path, fuses, "ambient_from_board", true)?,
            expect,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(name: &str, fuses: &str) -> Result<Scenario, LayoutError> {
        let path = std::env::temp_dir().join(format!("{name}-{}.toml", std::process::id()));
        let text = format!(
            "board = \"b\"\nconfig = \"c\"\nt_end = 1\n\
             [source]\npad = \"J1.1\"\ncurrent_a = 1\n[fuses]\npart = \"f\"\nrefs = [\"F1\"]\n{fuses}"
        );
        std::fs::write(&path, text).expect("valid");
        let read = Scenario::read(&path);
        std::fs::remove_file(&path).expect("valid");
        read
    }

    #[test]
    fn a_scenario_takes_the_ambient_from_the_board_and_expects_nothing_by_default() {
        let s = read("scenario-defaults", "rating_a = 2\n").expect("valid");
        assert!(s.ambient_from_board);
        assert_eq!((s.contact_ohm, s.expect), (0.0, Expect::default()));
        assert_eq!(s.title, s.name);
    }

    #[test]
    fn a_scenario_without_a_fuse_rating_is_refused() {
        let e = read("scenario-rating", "").expect_err("refused");
        assert_eq!(e.code, "E0705");
        // Line 7 is [fuses].
        assert!(
            e.message.ends_with(".toml:7: 'rating_a' missing"),
            "{}",
            e.message
        );
    }
}
