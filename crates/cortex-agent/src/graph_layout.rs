//! Deterministic force-directed layout (Fruchterman-Reingold style) into a
//! 1000x1000 box. Same input and seed always give the same points.

use std::collections::BTreeMap;

const SIZE: f64 = 1000.0;
const ITERATIONS: usize = 100;
/// above this many nodes the O(n^2) repulsion pass gets too slow, so the
/// points go on a fixed spiral instead (still deterministic, no edges used)
const MAX_FORCE_NODES: usize = 400;

/// splitmix64 step, returns a value in [0, 1)
fn next_unit(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// sunflower spiral: even spacing, no overlap, centered in the box
fn spiral(n: usize) -> Vec<(f64, f64)> {
    (0..n)
        .map(|i| {
            let r = 450.0 * ((i as f64 + 0.5) / n as f64).sqrt();
            let a = i as f64 * 2.399_963_229_728_653;
            (SIZE / 2.0 + r * a.cos(), SIZE / 2.0 + r * a.sin())
        })
        .collect()
}

/// scale uniformly (keeps the aspect) so the larger extent spans the box,
/// then center the other axis
fn normalize(pos: &mut [(f64, f64)]) {
    let (mut lx, mut ly, mut hx, mut hy) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in pos.iter() {
        lx = lx.min(x);
        hx = hx.max(x);
        ly = ly.min(y);
        hy = hy.max(y);
    }
    let span = (hx - lx).max(hy - ly).max(1e-9);
    let s = SIZE / span;
    let (ox, oy) = ((SIZE - (hx - lx) * s) / 2.0, (SIZE - (hy - ly) * s) / 2.0);
    for p in pos.iter_mut() {
        p.0 = ((p.0 - lx) * s + ox).clamp(0.0, SIZE);
        p.1 = ((p.1 - ly) * s + oy).clamp(0.0, SIZE);
    }
}

/// Place `n` nodes. `edges` maps (a, b) to a weight; heavier edges pull
/// harder. Out-of-range and self edges are ignored.
pub fn layout(n: usize, edges: &BTreeMap<(usize, usize), u32>, seed: u64) -> Vec<(f64, f64)> {
    match n {
        0 => return Vec::new(),
        1 => return vec![(SIZE / 2.0, SIZE / 2.0)],
        _ if n > MAX_FORCE_NODES => return spiral(n),
        _ => {}
    }
    let mut rng = seed;
    let mut pos: Vec<(f64, f64)> = (0..n)
        .map(|_| (next_unit(&mut rng) * SIZE, next_unit(&mut rng) * SIZE))
        .collect();
    // ideal edge length for an even spread over the box
    let k = (SIZE * SIZE / n as f64).sqrt();

    for it in 0..ITERATIONS {
        // temperature: max step per iteration, cooling linearly to ~1
        let temp = SIZE / 10.0 * (1.0 - it as f64 / ITERATIONS as f64) + 1.0;
        let mut disp = vec![(0.0f64, 0.0f64); n];
        for i in 0..n {
            for j in (i + 1)..n {
                let (mut dx, mut dy) = (pos[i].0 - pos[j].0, pos[i].1 - pos[j].1);
                let mut d2 = dx * dx + dy * dy;
                if d2 < 1e-6 {
                    // coincident: push apart along a fixed per-pair direction
                    dx = 1.0 + (i as f64) * 0.01;
                    dy = 1.0 - (j as f64) * 0.01;
                    d2 = dx * dx + dy * dy;
                }
                // repulsion k^2/d as a vector: (dx/d) * k^2/d
                let f = k * k / d2;
                disp[i].0 += dx * f;
                disp[i].1 += dy * f;
                disp[j].0 -= dx * f;
                disp[j].1 -= dy * f;
            }
        }
        for (&(a, b), &w) in edges {
            if a == b || a >= n || b >= n {
                continue;
            }
            let (dx, dy) = (pos[a].0 - pos[b].0, pos[a].1 - pos[b].1);
            // attraction d^2/k as a vector is (dx/d) * d^2/k = dx * d/k,
            // scaled up by log weight
            let d = (dx * dx + dy * dy).sqrt();
            let f = d / k * (1.0 + f64::from(w.max(1)).ln());
            disp[a].0 -= dx * f;
            disp[a].1 -= dy * f;
            disp[b].0 += dx * f;
            disp[b].1 += dy * f;
        }
        for (p, d) in pos.iter_mut().zip(&disp) {
            let len = (d.0 * d.0 + d.1 * d.1).sqrt();
            if len > 0.0 {
                let step = len.min(temp) / len;
                p.0 += d.0 * step;
                p.1 += d.1 * step;
            }
        }
    }
    normalize(&mut pos);
    pos
}
