// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Mutual inductance of coils (LoHuWiKa#362). References: the closed formula of two parallel
//! filaments (Grover), written here again, and the inductance of one coil out of two halves.

mod common;

use common::Dir;
use lohuwika_layout::coil::{CoilBoard, CoilValues, Field};
use lohuwika_math as m;

type Pt = (f64, f64);

const LAYERS: [&str; 4] = ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"];
/// Thickness of the board and distance of two of its layers, mm.
const HEIGHT: f64 = 1.6;

/// A coil: name, net, layer, corners of its track, ends swapped.
struct Track<'a> {
    name: &'a str,
    net: &'a str,
    layer: usize,
    line: &'a [Pt],
    back: bool,
}

const WIDTH: f64 = 0.3;

/// Coils of `tracks` on a board of four layers with their currents.
fn solve(name: &str, tracks: &[Track<'_>], grid: f64) -> Vec<(CoilValues, Field)> {
    let dir = Dir::new(name);
    let mut copper = String::new();
    let mut config = format!("[dc]\ngrid_mm = {grid}\n");
    for t in tracks {
        let layer = LAYERS[t.layer];
        for w in t.line.windows(2) {
            copper += &format!(
                "(segment (start {} {}) (end {} {}) (width {WIDTH}) (layer \"{layer}\") (net \"{}\"))\n",
                w[0].0, w[0].1, w[1].0, w[1].1, t.net
            );
        }
        // An end is the square of the track width at the end of the line.
        let end = |p: Pt| {
            let r = WIDTH / 2.0 + 0.01;
            format!(
                "{{ layer = \"{layer}\", from = [{}, {}], to = [{}, {}] }}",
                p.0 - r,
                p.1 - r,
                p.0 + r,
                p.1 + r
            )
        };
        let (a, b) = (end(t.line[0]), end(t.line[t.line.len() - 1]));
        let (from, to) = if t.back { (b, a) } else { (a, b) };
        config += &format!(
            "[[coil]]\nname = \"{}\"\nfrom = {from}\nto = {to}\n",
            t.name
        );
    }
    let text = format!(
        "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness {HEIGHT}))\n\
         (layers (0 \"F.Cu\" signal) (4 \"In1.Cu\" signal) (6 \"In2.Cu\" signal) (2 \"B.Cu\" signal) \
         (25 \"Edge.Cuts\" user))\n{copper}\
         (gr_rect (start 0 0) (end 60 60) (stroke (width 0.05) (type solid)) (fill no) \
         (layer \"Edge.Cuts\")))\n"
    );
    let path = dir.write("b.kicad_pcb", &text);
    dir.write("lohuwika-layout.toml", &config);
    let board = CoilBoard::read(&path, None).unwrap_or_else(|e| panic!("{e}"));
    let one = |t: &Track<'_>| {
        let coil = board.coil(t.name).expect("coil");
        board.solve_field(coil).unwrap_or_else(|e| panic!("{e}"))
    };
    tracks.iter().map(one).collect()
}

/// Mutual inductance in H of two parallel filaments on `a` and `b` (m) of one axis, `d` apart.
fn parallel(a: Pt, b: Pt, d: f64) -> f64 {
    let f = |x: f64| x * m::ln(x / d + (x * x / (d * d) + 1.0).sqrt()) - (x * x + d * d).sqrt();
    1e-7 * (f(b.1 - a.0) - f(b.1 - a.1) - f(b.0 - a.0) + f(b.0 - a.1))
}

/// Sum over all sides of two lines (mm), `z` mm apart. Sides at a right angle have no part.
fn closed_formula(a: &[Pt], b: &[Pt], z: f64) -> f64 {
    let k = 1e-3;
    let mut sum = 0.0;
    for p in a.windows(2) {
        for q in b.windows(2) {
            let along_x = |w: &[Pt]| w[0].1 == w[1].1;
            if along_x(p) != along_x(q) {
                continue;
            }
            let of = |w: &[Pt]| {
                if along_x(w) {
                    ((w[0].0 * k, w[1].0 * k), w[0].1 * k)
                } else {
                    ((w[0].1 * k, w[1].1 * k), w[0].0 * k)
                }
            };
            let ((s, u), (t, v)) = (of(p), of(q));
            let d = ((u - v) * (u - v) + z * z * k * k).sqrt();
            sum += parallel(s, t, d);
        }
    }
    sum
}

/// Square with the side `a` around (30, 30), open by 1 mm in the middle of the top side.
fn square(a: f64) -> [Pt; 6] {
    let (lo, hi) = (30.0 - a / 2.0, 30.0 + a / 2.0);
    [
        (30.5, lo),
        (hi, lo),
        (hi, hi),
        (lo, hi),
        (lo, lo),
        (29.5, lo),
    ]
}

/// The line between the areas of its ends.
fn shortened(line: &[Pt; 6]) -> [Pt; 6] {
    let mut l = *line;
    l[0].0 += WIDTH / 2.0;
    l[5].0 -= WIDTH / 2.0;
    l
}

fn fits(got: f64, want: f64) -> bool {
    (got / want - 1.0).abs() <= 0.02
}

/// C5, C6: two coaxial square coils, three distances.
#[test]
fn c5_c6_coaxial_squares_have_the_mutual_inductance_of_the_formula() {
    let (one, two) = (square(30.0), square(24.0));
    let coil = |name, net, layer, line, back| Track {
        name,
        net,
        layer,
        line,
        back,
    };
    let tracks = [
        coil("top", "A", 0, &one[..], false),
        coil("in1", "B", 1, &one[..], false),
        coil("in2", "C", 2, &one[..], false),
        coil("bottom", "D", 3, &one[..], false),
        coil("small", "E", 3, &two[..], true),
    ];
    // The small one lies inside of the large one on the same layer.
    let all = solve("coupling-c5", &tracks, 0.1);
    let line = shortened(&one);
    for (k, (_, other)) in all.iter().enumerate().take(4).skip(1) {
        let got = all[0].1.mutual(other);
        let want = closed_formula(&line, &line, HEIGHT / 3.0 * k as f64);
        println!(
            "{k}: {got:e} H, formula {want:e} H, {:.3} %",
            (got / want - 1.0) * 100.0
        );
        assert!(fits(got, want), "{k}: {got} H, formula {want} H");
        assert!(!fits(got * 1.05, want) && !fits(-got, want));
        assert!((other.mutual(&all[0].1) / got - 1.0).abs() < 1e-12);
    }
    // Another size, layer and direction.
    let inner = shortened(&two);
    for (k, z) in [(0, HEIGHT), (3, 0.0)] {
        let got = all[k].1.mutual(&all[4].1);
        let want = -closed_formula(&line, &inner, z);
        println!(
            "{k}: {got:e} H, formula {want:e} H, {:.3} %",
            (got / want - 1.0) * 100.0
        );
        assert!(fits(got, want), "{k}: {got} H, formula {want} H");
    }
}

/// The inductance of a coil is the sum over its halves: `L = La + Lb + 2 M`, also for coils whose
/// grids start at different cells.
#[test]
fn two_halves_make_the_whole() {
    let whole: [Pt; 4] = [
        (10.05, 10.05),
        (40.05, 10.05),
        (40.05, 14.05),
        (10.05, 14.05),
    ];
    let line = |name, line, back| Track {
        name,
        net: "A",
        layer: 0,
        line,
        back,
    };
    let l = solve("coupling-whole", &[line("w", &whole[..], false)], 0.1);
    let l = l[0].0.inductance_h;
    // Cut in the middle of the short side; the areas of the ends carry no current there.
    let (a, b) = (
        [whole[0], whole[1], (40.05, 12.05)],
        [(40.05, 12.05), whole[2], whole[3]],
    );
    let of = |net: &'static str, name, t, back| Track {
        name,
        net,
        layer: 0,
        line: t,
        back,
    };
    let one = solve("coupling-half-a", &[of("A", "a", &a[..], false)], 0.1);
    let two = solve("coupling-half-b", &[of("B", "b", &b[..], false)], 0.1);
    let turned = solve("coupling-half-c", &[of("B", "b", &b[..], true)], 0.1);
    let mutual = one[0].1.mutual(&two[0].1);
    assert!((one[0].1.mutual(&turned[0].1) / mutual + 1.0).abs() < 1e-9);
    let sum = one[0].0.inductance_h + two[0].0.inductance_h + 2.0 * mutual;
    assert!((sum / l - 1.0).abs() < 0.02, "{sum} H, whole {l} H");
    // The halves run against each other: without their coupling the sum is far off.
    assert!(mutual < 0.0 && ((sum - 2.0 * mutual) / l - 1.0).abs() > 0.2);
}
