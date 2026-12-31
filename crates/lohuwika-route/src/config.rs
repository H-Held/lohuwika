// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[route]` section of `lohuwika-layout.toml` (R3):
//!
//! ```toml
//! [route.layers]
//! "In1.Cu" = "blocked"   # plane layer: no tracks, vias pass, plane zones are via targets
//! "In2.Cu" = "route"
//! ```
//!
//! Layers not listed are routed. Other sections belong to the layout tools and are skipped.
//!
//! `[route] order` names the nets that go first, `[route.pairs]` the differential pairs,
//! `[[route.match]]` the groups of nets with the same length (LoHuWiKa#108).
//!
//! `[route.post]` sets the post steps (LoHuWiKa#240): `stitch_pitch_mm`,
//! `zone_via_clearance_mm`, `shield_pitch_mm`, `shield_net`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lohuwika_libformat::toml::{self, Data};

use crate::RouteError;

/// Default file name, next to the board (shared with `lohuwika layout`).
pub const DEFAULT_NAME: &str = "lohuwika-layout.toml";
/// Name of the config file before the rename; used when `lohuwika-layout.toml` is missing.
pub const OLD_DEFAULT_NAME: &str = "mspice-layout.toml"; // alter-name-fallback

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub path: PathBuf,
    /// Layer name to `true` = route, `false` = blocked.
    pub layers: BTreeMap<String, bool>,
    /// `[route.post]`.
    pub post: PostConfig,
    /// `[route] order`: nets in the order of their priority.
    pub order: Vec<String>,
    /// `[route.pairs]`.
    pub pairs: PairConfig,
    /// `[[route.match]]`.
    pub matches: Vec<MatchGroup>,
}

/// Differential pairs, `[route.pairs]` (LoHuWiKa#108).
#[derive(Clone, Debug, PartialEq)]
pub struct PairConfig {
    /// Also pairs by the names of the nets (`_P` and `_N`, `+` and `-`).
    pub by_name: bool,
    /// Pairs with other names: positive and negative net.
    pub nets: Vec<(String, String)>,
    /// Allowed length of a net outside of the coupled section, mm.
    pub max_uncoupled: f64,
    /// The config has this part: too much uncoupled length is an error.
    pub given: bool,
}

impl Default for PairConfig {
    fn default() -> Self {
        PairConfig {
            by_name: true,
            nets: Vec::new(),
            max_uncoupled: 2.0,
            given: false,
        }
    }
}

/// Nets with the same length, `[[route.match]]` (LoHuWiKa#108).
#[derive(Clone, Debug, PartialEq)]
pub struct MatchGroup {
    /// `name`, or the names of the nets.
    pub name: String,
    pub nets: Vec<String>,
    /// Allowed difference to the longest net, mm.
    pub tolerance: f64,
}

/// Settings of the post steps, `[route.post]` (LoHuWiKa#240).
#[derive(Clone, Debug, PartialEq)]
pub struct PostConfig {
    /// Distance of the stitching vias, mm.
    pub stitch_pitch: f64,
    /// Pad edge to via edge for `--zone-vias`, mm (rework clearance).
    pub zone_via_clearance: f64,
    /// Distance of the shield vias along the tracks, mm.
    pub shield_pitch: f64,
    /// Net of the shield vias.
    pub shield_net: String,
}

impl Default for PostConfig {
    fn default() -> Self {
        PostConfig {
            stitch_pitch: 2.5,
            zone_via_clearance: 0.6,
            shield_pitch: 1.5,
            shield_net: "GND".to_owned(),
        }
    }
}

impl Config {
    /// Every net name in the config of LoHuWiKa#108.
    pub fn named_nets(&self) -> impl Iterator<Item = &String> {
        let pairs = self.pairs.nets.iter().flat_map(|(p, n)| [p, n]);
        let matches = self.matches.iter().flat_map(|g| &g.nets);
        self.order.iter().chain(pairs).chain(matches)
    }

    pub fn blocked(&self) -> Vec<String> {
        self.layers
            .iter()
            .filter(|(_, r)| !**r)
            .map(|(n, _)| n.clone())
            .collect()
    }
}

fn invalid(path: &Path, line: usize, why: &str) -> RouteError {
    RouteError::input(
        "E1367",
        format!("invalid config {}:{line}: {why}", path.display()),
    )
}

/// Load the config: `explicit`, else `lohuwika-layout.toml` next to the board if it exists.
pub fn load(explicit: Option<&Path>, board: &Path) -> Result<Config, RouteError> {
    let path = match explicit {
        Some(p) => p.to_owned(),
        None => {
            let mut p = board.with_file_name(DEFAULT_NAME);
            if !p.is_file() {
                p = board.with_file_name(OLD_DEFAULT_NAME);
            }
            if !p.is_file() {
                return Ok(Config::default());
            }
            p
        }
    };
    let bytes = std::fs::read(&path).map_err(|e| {
        RouteError::input(
            "E1367",
            format!("cannot read config '{}': {e}", path.display()),
        )
    })?;
    let doc = toml::parse_bytes(&bytes).map_err(|e| invalid(&path, e.pos.line, &e.message))?;
    let mut cfg = Config {
        path: path.clone(),
        ..Config::default()
    };
    let Some(route) = doc.entry("route") else {
        return Ok(cfg);
    };
    let Data::Table(t) = &route.value.data else {
        return Err(invalid(
            &path,
            route.key_span.start.line,
            "[route] must be a table",
        ));
    };
    for e in &t.entries {
        let line = e.key_span.start.line;
        if e.key == "post" {
            post(&path, line, &e.value, &mut cfg.post)?;
            continue;
        }
        match e.key.as_str() {
            "order" => {
                cfg.order = names(&path, line, "route.order", &e.value)?;
                continue;
            }
            "pairs" => {
                cfg.pairs = pairs(&path, line, &e.value)?;
                continue;
            }
            "match" => {
                cfg.matches = matches(&path, line, &e.value)?;
                continue;
            }
            _ => {}
        }
        if e.key != "layers" {
            return Err(invalid(
                &path,
                line,
                &format!("unknown key 'route.{}'", e.key),
            ));
        }
        let Data::Table(ls) = &e.value.data else {
            return Err(invalid(&path, line, "[route.layers] must be a table"));
        };
        for l in &ls.entries {
            let line = l.key_span.start.line;
            let mode = match l.value.as_str() {
                Some("route") => true,
                Some("blocked") => false,
                _ => {
                    return Err(invalid(
                        &path,
                        line,
                        &format!("layer '{}' must be \"route\" or \"blocked\"", l.key),
                    ))
                }
            };
            cfg.layers.insert(l.key.clone(), mode);
        }
    }
    Ok(cfg)
}

/// Largest pitch, clearance, length or tolerance, mm.
const MAX_POST_MM: f64 = 100.0;

/// List of different net names.
fn names(
    path: &Path,
    line: usize,
    key: &str,
    value: &toml::Node,
) -> Result<Vec<String>, RouteError> {
    let bad = || {
        invalid(
            path,
            line,
            &format!("{key} must be a list of different net names"),
        )
    };
    let Data::Array(list) = &value.data else {
        return Err(bad());
    };
    let mut out: Vec<String> = Vec::new();
    for n in list {
        match n.as_str() {
            Some(n) if !n.is_empty() && !out.iter().any(|o| o == n) => out.push(n.to_owned()),
            _ => return Err(bad()),
        }
    }
    Ok(out)
}

/// Number `> 0` (`zero`: or 0) and at most 100 mm.
fn millimetres(
    path: &Path,
    line: usize,
    key: &str,
    value: &toml::Node,
    zero: bool,
) -> Result<f64, RouteError> {
    let ok = |v: &f64| *v <= MAX_POST_MM && (*v > 0.0 || zero && *v == 0.0);
    value.as_f64().filter(ok).ok_or_else(|| {
        let sign = if zero { "≥" } else { ">" };
        let text = format!("{key} must be a number {sign} 0 and ≤ {MAX_POST_MM} mm");
        invalid(path, line, &text)
    })
}

fn pairs(path: &Path, line: usize, value: &toml::Node) -> Result<PairConfig, RouteError> {
    let mut out = PairConfig {
        given: true,
        ..PairConfig::default()
    };
    let Data::Table(t) = &value.data else {
        return Err(invalid(path, line, "[route.pairs] must be a table"));
    };
    for e in &t.entries {
        let line = e.key_span.start.line;
        match e.key.as_str() {
            "by_name" => match e.value.data {
                Data::Bool(on) => out.by_name = on,
                _ => {
                    let text = "route.pairs.by_name must be true or false";
                    return Err(invalid(path, line, text));
                }
            },
            "max_uncoupled_mm" => {
                let key = "route.pairs.max_uncoupled_mm";
                out.max_uncoupled = millimetres(path, line, key, &e.value, true)?;
            }
            "nets" => {
                let bad = || {
                    let text = "route.pairs.nets must be a list of [\"positive\", \"negative\"]";
                    invalid(path, line, text)
                };
                let Data::Array(list) = &e.value.data else {
                    return Err(bad());
                };
                for pair in list {
                    let two = names(path, line, "route.pairs.nets", pair).map_err(|_| bad())?;
                    let [p, n] = <[String; 2]>::try_from(two).map_err(|_| bad())?;
                    let used =
                        |x: &(String, String)| [&x.0, &x.1].iter().any(|o| **o == p || **o == n);
                    if out.nets.iter().any(used) {
                        let text = format!("route.pairs.nets: '{p}' or '{n}' is in two pairs");
                        return Err(invalid(path, line, &text));
                    }
                    out.nets.push((p, n));
                }
            }
            other => {
                let text = format!("unknown key 'route.pairs.{other}'");
                return Err(invalid(path, line, &text));
            }
        }
    }
    Ok(out)
}

fn matches(path: &Path, line: usize, value: &toml::Node) -> Result<Vec<MatchGroup>, RouteError> {
    let Data::Array(list) = &value.data else {
        return Err(invalid(
            path,
            line,
            "[[route.match]] must be a list of tables",
        ));
    };
    let mut out: Vec<MatchGroup> = Vec::new();
    for group in list {
        let Data::Table(t) = &group.data else {
            return Err(invalid(
                path,
                line,
                "[[route.match]] must be a list of tables",
            ));
        };
        let (mut name, mut nets, mut tolerance) = (None, Vec::new(), None);
        for e in &t.entries {
            let line = e.key_span.start.line;
            match e.key.as_str() {
                "name" => match e.value.as_str() {
                    Some(n) if !n.is_empty() => name = Some(n.to_owned()),
                    _ => return Err(invalid(path, line, "route.match.name must be a text")),
                },
                "nets" => nets = names(path, line, "route.match.nets", &e.value)?,
                "tolerance_mm" => {
                    let key = "route.match.tolerance_mm";
                    tolerance = Some(millimetres(path, line, key, &e.value, false)?);
                }
                other => {
                    let text = format!("unknown key 'route.match.{other}'");
                    return Err(invalid(path, line, &text));
                }
            }
        }
        let Some(tolerance) = tolerance.filter(|_| nets.len() >= 2) else {
            let text = "[[route.match]] needs nets (two or more) and tolerance_mm";
            return Err(invalid(path, line, text));
        };
        let twice = nets
            .iter()
            .find(|&n| out.iter().any(|g| g.nets.contains(n)));
        if let Some(n) = twice {
            let text = format!("[[route.match]]: '{n}' is in two groups");
            return Err(invalid(path, line, &text));
        }
        out.push(MatchGroup {
            name: name.unwrap_or_else(|| nets.join(",")),
            nets,
            tolerance,
        });
    }
    Ok(out)
}

fn post(
    path: &Path,
    line: usize,
    value: &lohuwika_libformat::toml::Node,
    out: &mut PostConfig,
) -> Result<(), RouteError> {
    let Data::Table(t) = &value.data else {
        return Err(invalid(path, line, "[route.post] must be a table"));
    };
    for e in &t.entries {
        let line = e.key_span.start.line;
        let number = || {
            e.value
                .as_f64()
                .filter(|v| *v > 0.0 && *v <= MAX_POST_MM)
                .ok_or_else(|| {
                    invalid(
                        path,
                        line,
                        &format!(
                            "route.post.{} must be a number > 0 and ≤ {MAX_POST_MM} mm",
                            e.key
                        ),
                    )
                })
        };
        match e.key.as_str() {
            "stitch_pitch_mm" => out.stitch_pitch = number()?,
            "zone_via_clearance_mm" => out.zone_via_clearance = number()?,
            "shield_pitch_mm" => out.shield_pitch = number()?,
            "shield_net" => match e.value.as_str() {
                Some(n) if !n.is_empty() => out.shield_net = n.to_owned(),
                _ => {
                    return Err(invalid(
                        path,
                        line,
                        "route.post.shield_net must be a net name",
                    ))
                }
            },
            other => {
                return Err(invalid(
                    path,
                    line,
                    &format!("unknown key 'route.post.{other}'"),
                ))
            }
        }
    }
    Ok(())
}
