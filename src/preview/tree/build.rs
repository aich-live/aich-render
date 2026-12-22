// Keep binary SAH decisions while packing two levels into each branch.
// Binned surface-area split; any tree gives the same nearest distance, so only speed depends on it.
use super::*;

const BINS: usize = 16;
fn area(lo: V, hi: V) -> f64 {
    let [x, y, z] = sub(hi, lo).map(|v| v.max(0.));
    x * y + y * z + z * x
}
pub(super) fn bounds(faces: &[Face]) -> (V, V) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in faces.iter().flatten() {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (lo, hi)
}
pub(super) fn split(faces: &mut [Face], lo: V, hi: V) -> Option<usize> {
    if faces.len() <= 4 {
        return None;
    }
    let mut best: Option<(f64, usize, f64)> = None;
    for axis in 0..3 {
        let (mut c0, mut c1) = (f64::INFINITY, f64::NEG_INFINITY);
        for f in faces.iter() {
            c0 = c0.min(centre(f, axis));
            c1 = c1.max(centre(f, axis));
        }
        if c1 <= c0 {
            continue;
        }
        let (cost, at) = axis_cost(faces, axis, c0, c1);
        if cost.is_finite() && best.is_none_or(|(c, _, _)| cost < c) {
            best = Some((cost, axis, at));
        }
    }
    let leaf = area(lo, hi) * faces.len() as f64;
    let (cost, axis, at) = best?;
    if cost >= leaf && faces.len() <= 16 {
        return None;
    }
    let mut mid = 0;
    for i in 0..faces.len() {
        if centre(&faces[i], axis) < at {
            faces.swap(i, mid);
            mid += 1;
        }
    }
    (mid > 0 && mid < faces.len()).then_some(mid)
}

fn centre(f: &Face, a: usize) -> f64 {
    (f[0][a] + f[1][a] + f[2][a]) / 3.
}

fn axis_cost(faces: &[Face], axis: usize, c0: f64, c1: f64) -> (f64, f64) {
    let mut best = (f64::INFINITY, 0.);
    let bin =
        |f: &Face| (((centre(f, axis) - c0) / (c1 - c0) * BINS as f64) as usize).min(BINS - 1);
    let mut boxes = [([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]); BINS];
    let mut counts = [0usize; BINS];
    for f in faces.iter() {
        let b = bin(f);
        counts[b] += 1;
        for p in f {
            for i in 0..3 {
                boxes[b].0[i] = boxes[b].0[i].min(p[i]);
                boxes[b].1[i] = boxes[b].1[i].max(p[i]);
            }
        }
    }
    let merge = |a: (V, V), b: (V, V)| -> (V, V) {
        (
            std::array::from_fn(|i| a.0[i].min(b.0[i])),
            std::array::from_fn(|i| a.1[i].max(b.1[i])),
        )
    };
    let mut right = [(0.0, 0usize); BINS];
    let (mut acc, mut n) = (boxes[BINS - 1], 0);
    for b in (1..BINS).rev() {
        acc = merge(acc, boxes[b]);
        n += counts[b];
        right[b] = (area(acc.0, acc.1), n);
    }
    let (mut acc, mut n) = (boxes[0], 0);
    for b in 1..BINS {
        acc = merge(acc, boxes[b - 1]);
        n += counts[b - 1];
        let cost = area(acc.0, acc.1) * n as f64 + right[b].0 * right[b].1 as f64;
        if n > 0 && right[b].1 > 0 && cost < best.0 {
            best = (cost, c0 + (c1 - c0) * b as f64 / BINS as f64);
        }
    }
    best
}
