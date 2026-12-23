// Conservative Float32 test of four boxes. Rounding can only add boxes, never lose one that
// the exact test accepts, and the triangle test alone decides the hits.
use super::*;
use lanes::{at_most4, load4, max4, min4, mul4, splat4, store4, sub4, Single};

// Covers three rounded operations per plane, on the entry and on the exit.
const SLACK: f32 = 1. + 1. / 1048576.;

// A probe position moved down and up by more than its Float32 rounding.
pub struct Origin {
    pub p: V,
    shifted: [[Single; 3]; 2],
}

impl Origin {
    pub fn new(p: V) -> Self {
        let shift = |side: f64| p.map(|v| splat4((v + side * (v.abs() / 4194304. + 1e-20)) as f32));
        Self {
            p,
            shifted: [shift(1.), shift(-1.)],
        }
    }
}

// Distances up to this bound may still contain a nearer face.
pub(super) fn reach(best: f64) -> f32 {
    best as f32 * SLACK
}

#[inline(always)]
pub(super) fn entries(
    node: &Node,
    origin: &Origin,
    dir: &Direction,
    limit: f32,
) -> (u32, [f32; 4]) {
    let mut near = splat4(0.);
    let mut far = splat4(limit);
    for i in 0..3 {
        let side = dir.sign[i];
        let inv = splat4(dir.inv[i]);
        // Shift the origin so that the entry comes earlier and the exit later.
        let entry = sub4(load4(&node.planes[i][side]), origin.shifted[side][i]);
        let exit = sub4(
            load4(&node.planes[i][side ^ 1]),
            origin.shifted[side ^ 1][i],
        );
        near = max4(near, mul4(entry, inv));
        far = min4(far, mul4(exit, inv));
    }
    (at_most4(near, mul4(far, splat4(SLACK))), store4(near))
}
