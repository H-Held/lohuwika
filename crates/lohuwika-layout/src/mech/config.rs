// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Config of `lohuwika mech` (LoHuWiKa#103): `[mech]` material and mesh, `[[hole]]` supports,
//! `[[clamp]]` edge clamps, `[[mass]]` part masses. Format: `docs/api/mech.md`.

use std::path::{Path, PathBuf};

use lohuwika_libformat::toml::{self, Node, Table};

use crate::geom::Pt;
use crate::{sha256, LayoutError};

/// Default file name, looked up next to the board.
pub const DEFAULT_NAME: &str = "lohuwika-mech.toml";
/// Name of the config file before the rename; used when `lohuwika-mech.toml` is missing.
pub const OLD_DEFAULT_NAME: &str = "mspice-mech.toml"; // alter-name-fallback
/// FR-4 defaults (ticket, assumed): E 22 GPa, nu 0.15, rho 1900 kg/m^3.
pub const E_GPA: f64 = 22.0;
pub const NU: f64 = 0.15;
pub const RHO_KG_M3: f64 = 1900.0;
/// Default element size in mm. 100 x 80 mm board: first frequency changes by 0.1 % when
/// halved (LoHuWiKa#103 R7, `tests/mech.rs`).
pub const ELEMENT_MM: f64 = 2.5;
/// Largest number of grid cells; finer meshes take too long for the banded solver.
pub const MAX_CELLS: usize = 200_000;

/// Support type of a hole or clamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    Fixed,
    Pinned,
    Free,
}

impl Support {
    pub fn as_str(self) -> &'static str {
        match self {
            Support::Fixed => "fixed",
            Support::Pinned => "pinned",
            Support::Free => "free",
        }
    }

    fn parse(s: &str) -> Option<Support> {
        match s {
            "fixed" => Some(Support::Fixed),
            "pinned" => Some(Support::Pinned),
            "free" => Some(Support::Free),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub reference: String,
    pub support: Support,
    pub line: usize,
}

/// Edge clamp: boundary nodes near the straight segment `from`-`to` (board mm).
#[derive(Clone, Debug, PartialEq)]
pub struct Clamp {
    pub from: Pt,
    pub to: Pt,
    pub support: Support,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mass {
    pub reference: String,
    pub mass_g: f64,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MechConfig {
    /// Empty without a config file.
    pub path: PathBuf,
    pub sha256: String,
    pub e_gpa: f64,
    pub nu: f64,
    pub rho_kg_m3: f64,
    /// Overrides the board thickness.
    pub thickness_mm: Option<f64>,
    pub element_mm: f64,
    pub holes: Vec<Hole>,
    pub clamps: Vec<Clamp>,
    pub masses: Vec<Mass>,
}

impl Default for MechConfig {
    fn default() -> Self {
        MechConfig {
            path: PathBuf::new(),
            sha256: String::new(),
            e_gpa: E_GPA,
            nu: NU,
            rho_kg_m3: RHO_KG_M3,
            thickness_mm: None,
            element_mm: ELEMENT_MM,
            holes: Vec::new(),
            clamps: Vec::new(),
            masses: Vec::new(),
        }
    }
}

fn invalid(path: &Path, line: usize, what: &str) -> LayoutError {
    LayoutError::input(
        "E1334",
        format!("invalid config {}:{line}: {what}", path.display()),
    )
}

/// Load `explicit`, or `lohuwika-mech.toml` next to the board if it exists, or the defaults.
pub fn load(explicit: Option<&Path>, board: &Path) -> Result<MechConfig, LayoutError> {
    let path = match explicit {
        Some(p) => p.to_owned(),
        None => {
            let mut p = board.with_file_name(DEFAULT_NAME);
            if !p.is_file() {
                p = board.with_file_name(OLD_DEFAULT_NAME);
            }
            if !p.is_file() {
                return Ok(MechConfig::default());
            }
            p
        }
    };
    let bytes = std::fs::read(&path).map_err(|e| {
        LayoutError::input(
            "E1334",
            format!("cannot read config '{}': {e}", path.display()),
        )
    })?;
    let text = String::from_utf8_lossy(&bytes);
    let doc = toml::parse(&text).map_err(|e| invalid(&path, e.pos.line, &e.message))?;
    let mut cfg = MechConfig {
        path: path.clone(),
        sha256: sha256::hex(&bytes),
        ..MechConfig::default()
    };
    let p = path.as_path();
    for top in &doc.entries {
        let line = top.key_span.start.line;
        match top.key.as_str() {
            "mech" => {
                let t = table(p, &top.value, "mech")?;
                for e in &t.entries {
                    let l = e.key_span.start.line;
                    let v = || positive(p, &e.value, &e.key);
                    match e.key.as_str() {
                        "e_gpa" => cfg.e_gpa = v()?,
                        "rho_kg_m3" => cfg.rho_kg_m3 = v()?,
                        "thickness_mm" => cfg.thickness_mm = Some(v()?),
                        "element_mm" => cfg.element_mm = v()?,
                        "nu" => {
                            cfg.nu = e
                                .value
                                .as_f64()
                                .filter(|x| (0.0..0.5).contains(x))
                                .ok_or_else(|| {
                                    invalid(p, l, "'nu' must be a number 0 <= nu < 0.5")
                                })?
                        }
                        other => return Err(unknown_key(p, other, l)),
                    }
                }
            }
            "hole" => {
                for t in tables(p, &top.value, "hole")? {
                    check_keys(p, t, &["ref", "support"])?;
                    let l = t.span.start.line;
                    cfg.holes.push(Hole {
                        reference: req_str(p, t, "ref", l)?,
                        support: support(p, t, l, true)?,
                        line: l,
                    });
                }
            }
            "clamp" => {
                for t in tables(p, &top.value, "clamp")? {
                    check_keys(p, t, &["from", "to", "support"])?;
                    let l = t.span.start.line;
                    cfg.clamps.push(Clamp {
                        from: point(p, t, "from", l)?,
                        to: point(p, t, "to", l)?,
                        support: support(p, t, l, false)?,
                    });
                }
            }
            "mass" => {
                for t in tables(p, &top.value, "mass")? {
                    check_keys(p, t, &["ref", "mass_g"])?;
                    let l = t.span.start.line;
                    let n = t
                        .get("mass_g")
                        .ok_or_else(|| invalid(p, l, "'mass_g' missing"))?;
                    cfg.masses.push(Mass {
                        reference: req_str(p, t, "ref", l)?,
                        mass_g: n
                            .as_f64()
                            .filter(|x| x.is_finite() && *x >= 0.0)
                            .ok_or_else(|| {
                                invalid(p, n.span.start.line, "'mass_g' must be a number >= 0")
                            })?,
                        line: l,
                    });
                }
            }
            other => return Err(unknown_key(p, other, line)),
        }
    }
    Ok(cfg)
}

fn unknown_key(path: &Path, key: &str, line: usize) -> LayoutError {
    invalid(path, line, &format!("unknown key '{key}'"))
}

fn check_keys(path: &Path, t: &Table, keys: &[&str]) -> Result<(), LayoutError> {
    for e in &t.entries {
        if !keys.contains(&e.key.as_str()) {
            return Err(unknown_key(path, &e.key, e.key_span.start.line));
        }
    }
    Ok(())
}

fn positive(path: &Path, n: &Node, key: &str) -> Result<f64, LayoutError> {
    n.as_f64()
        .filter(|x| x.is_finite() && *x > 0.0)
        .ok_or_else(|| {
            invalid(
                path,
                n.span.start.line,
                &format!("'{key}' must be a number > 0"),
            )
        })
}

fn table<'a>(path: &Path, n: &'a Node, key: &str) -> Result<&'a Table, LayoutError> {
    n.as_table()
        .ok_or_else(|| invalid(path, n.span.start.line, &format!("'{key}' must be a table")))
}

fn tables<'a>(path: &Path, n: &'a Node, key: &str) -> Result<Vec<&'a Table>, LayoutError> {
    let err = || {
        invalid(
            path,
            n.span.start.line,
            &format!("'{key}' must be an array of tables ([[{key}]])"),
        )
    };
    let items = n.as_array().ok_or_else(err)?;
    items.iter().map(|i| i.as_table().ok_or_else(err)).collect()
}

fn req_str(path: &Path, t: &Table, key: &str, line: usize) -> Result<String, LayoutError> {
    match t.get(key) {
        Some(n) => n
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| {
                invalid(
                    path,
                    n.span.start.line,
                    &format!("'{key}' must be a non-empty string"),
                )
            }),
        None => Err(invalid(path, line, &format!("'{key}' missing"))),
    }
}

/// `support`: `fixed`, `pinned` (default) or, for holes, `free`.
fn support(path: &Path, t: &Table, line: usize, hole: bool) -> Result<Support, LayoutError> {
    let Some(n) = t.get("support") else {
        return Ok(Support::Pinned);
    };
    let allowed = if hole {
        "'fixed', 'pinned' or 'free'"
    } else {
        "'fixed' or 'pinned'"
    };
    n.as_str()
        .and_then(Support::parse)
        .filter(|s| hole || *s != Support::Free)
        .ok_or_else(|| {
            invalid(
                path,
                n.span.start.line.max(line),
                &format!("'support' must be {allowed}"),
            )
        })
}

fn point(path: &Path, t: &Table, key: &str, line: usize) -> Result<Pt, LayoutError> {
    let err = |l: usize| invalid(path, l, &format!("'{key}' must be [x, y] in mm"));
    let n = t.get(key).ok_or_else(|| err(line))?;
    match n.as_array() {
        Some([x, y]) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Ok((x, y)),
            _ => Err(err(n.span.start.line)),
        },
        _ => Err(err(n.span.start.line)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(value: &str) -> (Table, &'static str) {
        let text = format!("[[hole]]\n{value}\n");
        let doc = toml::parse(&text).expect("valid");
        let t = doc.entries[0].value.as_array().expect("valid")[0]
            .as_table()
            .expect("valid")
            .clone();
        (t, "c")
    }

    #[test]
    fn a_support_is_pinned_unless_said_and_is_case_sensitive() {
        let of = |value: &str, hole: bool| {
            let (t, path) = node(value);
            support(Path::new(path), &t, 1, hole).map_err(|e| e.message)
        };
        assert_eq!(of("", false), Ok(Support::Pinned));
        assert_eq!(of("support = \"fixed\"", false), Ok(Support::Fixed));
        assert_eq!(of("support = \"free\"", true), Ok(Support::Free));
        let want = "invalid config c:2: 'support' must be 'fixed', 'pinned' or 'free'";
        assert_eq!(of("support = \"Fixed\"", true), Err(want.to_owned()));
    }

    #[test]
    fn the_name_of_a_support_reads_back() {
        for s in [Support::Fixed, Support::Pinned, Support::Free] {
            assert_eq!(Support::parse(s.as_str()), Some(s));
        }
        assert_eq!(Support::parse(""), None);
    }
}
