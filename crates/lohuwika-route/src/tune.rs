// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Length matching (LoHuWiKa#108): after routing, the shorter nets of a group get serpentines in
//! their straight tracks until they are as long as the longest one.
//!
//! One bump of height `h` between two vertical tracks, with its four corners cut by `c`, makes
//! the track `2 h - 4 (2 - sqrt 2) c` longer. `c` is at most half of the height, so a small
//! length needs only a small bump, and the last bump gives the exact length.

use lohuwika_layout::geom::{dist, Pt};

use crate::config::MatchGroup;
use crate::model::{Kind, Problem};
use crate::pairs::add_tracks;
use crate::shape::Shape;
use crate::smooth::{TrackOut, ViaOut};

/// `4 (2 - sqrt 2)`.
const CUT: f64 = 4.0 * (2.0 - std::f64::consts::SQRT_2);
/// Highest bump, mm.
const MAX_HEIGHT_MM: f64 = 10.0;
/// A bump that does not fit is tried again with this part of its height.
const SHRINK: f64 = 0.8;
/// Shorter pieces and lengths do not count, mm.
const TINY: f64 = 1e-6;

/// Result of one group.
#[derive(Clone, Debug, PartialEq)]
pub struct Matched {
    pub name: String,
    pub tolerance: f64,
    /// Length of the longest net.
    pub target: f64,
    /// Net and its length after matching.
    pub nets: Vec<(usize, f64)>,
}

impl Matched {
    /// Largest length that is missing, 0 when all nets are within the tolerance.
    pub fn shortfall(&self) -> f64 {
        let missing = self.nets.iter().map(|n| self.target - n.1);
        let worst = missing.fold(0.0, f64::max);
        if worst > self.tolerance + TINY {
            worst
        } else {
            0.0
        }
    }
}

/// Height of a bump that adds `extra` mm, with corners cut by at most `cut`.
fn height(extra: f64, cut: f64) -> f64 {
    let small = extra / (2.0 - CUT / 2.0);
    if small <= 2.0 * cut {
        small
    } else {
        (extra + CUT * cut) / 2.0
    }
}

fn added(height: f64, cut: f64) -> f64 {
    2.0 * height - CUT * cut.min(height / 2.0)
}

/// Length of all tracks of a net, the ones of the input board included.
pub fn length(net: usize, old: &[(usize, f64)], tracks: &[TrackOut]) -> f64 {
    let new = tracks.iter().filter(|t| t.net == net);
    let old = old.iter().filter(|o| o.0 == net);
    new.map(|t| dist(t.a, t.b)).sum::<f64>() + old.map(|o| o.1).sum::<f64>()
}

/// Match all `groups` (with their problem net indices and whether the net may change). `old`: lengths of tracks of the input
/// board. The first `coupled` tracks are coupled sections of pairs and stay. `p` is the board with its input copper and `tracks` and `vias` the new copper.
pub fn run(
    p: &Problem,
    groups: &[(MatchGroup, Vec<(usize, bool)>)],
    old: &[(usize, f64)],
    coupled: usize,
    tracks: &mut Vec<TrackOut>,
    vias: &[ViaOut],
) -> Vec<Matched> {
    if groups.is_empty() {
        return Vec::new();
    }
    let mut board = p.clone();
    add_tracks(&mut board, tracks);
    crate::post::add_vias(&mut board, vias);
    let mut out = Vec::new();
    for (group, nets) in groups {
        let now: Vec<f64> = nets.iter().map(|n| length(n.0, old, tracks)).collect();
        let target = now.iter().copied().fold(0.0, f64::max);
        for (&(k, free), &now) in nets.iter().zip(&now) {
            if free && target - now > group.tolerance {
                lengthen(&mut board, k, target - now, coupled, tracks);
            }
        }
        out.push(Matched {
            name: group.name.clone(),
            tolerance: group.tolerance,
            target,
            nets: (nets.iter())
                .map(|&(k, _)| (k, length(k, old, tracks)))
                .collect(),
        });
    }
    out
}

/// Make net `k` longer by `need`, or by as much as there is room for.
fn lengthen(
    board: &mut Problem,
    k: usize,
    mut need: f64,
    coupled: usize,
    tracks: &mut Vec<TrackOut>,
) {
    // The longest tracks first.
    let mut hosts: Vec<TrackOut> = tracks[coupled..]
        .iter()
        .filter(|t| t.net == k)
        .cloned()
        .collect();
    hosts.sort_by(|a, b| dist(b.a, b.b).total_cmp(&dist(a.a, a.b)));
    for host in hosts {
        if need <= TINY {
            return;
        }
        let Some(line) = serpentine(board, &host, &mut need) else {
            continue;
        };
        let new: Vec<TrackOut> = (line.windows(2))
            .filter(|w| dist(w[0], w[1]) > TINY)
            .map(|w| TrackOut {
                a: w[0],
                b: w[1],
                ..host.clone()
            })
            .collect();
        if let Some(at) = tracks.iter().position(|t| *t == host) {
            add_tracks(board, &new);
            tracks.splice(at..=at, new);
        }
    }
}

/// The track `host` with bumps; `need` becomes what is still missing. `None`: no bump fits.
fn serpentine(board: &Problem, host: &TrackOut, need: &mut f64) -> Option<Vec<Pt>> {
    let clearance = board.nets[host.net].rule.clearance;
    let w = host.width;
    // Distance of the centre lines inside of a bump and between two bumps.
    let pitch = w + clearance.max(2.0 * w);
    let cut = pitch / 3.0;
    let long = dist(host.a, host.b);
    let u = (
        (host.b.0 - host.a.0) / long.max(TINY),
        (host.b.1 - host.a.1) / long.max(TINY),
    );
    let near = nearby(board, host);
    let mut line = vec![host.a];
    let mut x = pitch;
    while x + 2.0 * pitch <= long && *need > TINY {
        let bump = [1.0, -1.0]
            .into_iter()
            .filter_map(|side| {
                let mut h = height(*need, cut).min(MAX_HEIGHT_MM);
                while h > w / 2.0 || added(h, cut) >= *need - TINY {
                    let points = shape(host.a, u, side, x, pitch, h, cut);
                    if fits(&near, host, &points) {
                        return Some((h, points));
                    }
                    if h <= w / 2.0 {
                        break;
                    }
                    h *= SHRINK;
                }
                None
            })
            .fold(None, |best: Option<(f64, Vec<Pt>)>, b| match best {
                Some(a) if a.0 >= b.0 => Some(a),
                _ => Some(b),
            });
        if let Some((h, points)) = bump {
            *need -= added(h, cut);
            line.extend(points);
        }
        x += 2.0 * pitch;
    }
    line.push(host.b);
    (line.len() > 2).then_some(line)
}

/// Points of a bump whose first vertical track is `x` mm after `a`.
fn shape(a: Pt, u: Pt, side: f64, x: f64, pitch: f64, h: f64, cut: f64) -> Vec<Pt> {
    let c = cut.min(h / 2.0);
    let v = (-u.1 * side, u.0 * side);
    [
        (x - c, 0.0),
        (x, c),
        (x, h - c),
        (x + c, h),
        (x + pitch - c, h),
        (x + pitch, h - c),
        (x + pitch, c),
        (x + pitch + c, 0.0),
    ]
    .into_iter()
    .map(|(s, t)| (a.0 + u.0 * s + v.0 * t, a.1 + u.1 * s + v.1 * t))
    .collect()
}

/// The board with only the copper that a bump of `host` can come near to.
fn nearby(board: &Problem, host: &TrackOut) -> Problem {
    let area = Shape::Capsule {
        a: host.a,
        b: host.b,
        r: MAX_HEIGHT_MM + 2.0 * host.width,
    };
    let widest = |it: &crate::model::Item| {
        let net = it.net.map_or(0.0, |k| board.nets[k].rule.clearance);
        net.max(it.clearance)
            .max(board.nets[host.net].rule.clearance)
            + board.rules.default_clearance()
            + board.rules.hole_clearance
    };
    let mut near = board.clone();
    (near.items).retain(|it| it.layers != 0 && it.shape.dist_to(&area) < widest(it));
    near.holes.retain(|h| {
        let hole = Shape::disc(h.c, h.r);
        hole.dist_to(&area) < board.rules.hole_clearance + board.rules.hole_to_hole
    });
    near
}

/// The bump keeps every rule, and its distance to the other copper of its own net.
fn fits(near: &Problem, host: &TrackOut, points: &[Pt]) -> bool {
    let tracks: Vec<TrackOut> = (points.windows(2))
        .filter(|w| dist(w[0], w[1]) > TINY)
        .map(|w| TrackOut {
            a: w[0],
            b: w[1],
            ..host.clone()
        })
        .collect();
    let clearance = near.nets[host.net].rule.clearance;
    let layer = 1u64 << host.layer;
    let own = near.items.iter().filter(|it| {
        let is_host =
            matches!(&it.shape, Shape::Capsule { a, b, .. } if (*a, *b) == (host.a, host.b));
        it.net == Some(host.net) && it.layers & layer != 0 && !(it.kind == Kind::Track && is_host)
    });
    for it in own {
        for t in &tracks {
            let copper = t.shape();
            if it.shape.dist_to(&copper) < clearance - TINY {
                return false;
            }
        }
    }
    crate::check::violations(near, &tracks, &[]).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long(points: &[Pt]) -> f64 {
        points.windows(2).map(|w| dist(w[0], w[1])).sum()
    }

    #[test]
    fn a_bump_adds_the_wanted_length() {
        for extra in [0.01, 0.2, 0.7, 3.0, 12.0] {
            let h = height(extra, 0.2);
            let mut line = vec![(0.0, 0.0)];
            line.extend(shape((0.0, 0.0), (0.6, 0.8), -1.0, 1.0, 0.6, h, 0.2));
            line.push((1.8, 2.4));
            assert!((long(&line) - 3.0 - extra).abs() < 1e-9, "{extra}");
            assert!((added(h, 0.2) - extra).abs() < 1e-9, "{extra}");
        }
    }

    #[test]
    fn the_shortfall_counts_only_beyond_the_tolerance() {
        let group = |tolerance| Matched {
            name: "bus".to_owned(),
            tolerance,
            target: 10.0,
            nets: vec![(0, 10.0), (1, 9.4)],
        };
        assert_eq!(group(0.7).shortfall(), 0.0);
        assert!((group(0.5).shortfall() - 0.6).abs() < 1e-12);
    }

    #[test]
    fn the_length_of_a_net_ignores_other_nets() {
        let t = |net| TrackOut {
            a: (0.0, 0.0),
            b: (3.0, 4.0),
            width: 0.2,
            layer: 0,
            net,
        };
        let old = [(0, 2.5), (1, 100.0)];
        assert_eq!(length(0, &old, &[t(0), t(1)]), 7.5);
        assert_eq!(length(2, &old, &[t(0)]), 0.0);
    }
}
