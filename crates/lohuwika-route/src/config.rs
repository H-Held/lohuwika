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
        layers: BTreeMap::new(),
        post: PostConfig::default(),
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

/// Largest pitch or clearance of `[route.post]`, mm.
const MAX_POST_MM: f64 = 100.0;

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
