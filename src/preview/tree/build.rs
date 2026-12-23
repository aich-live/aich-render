// Keep binary SAH decisions while packing two levels into each branch.
// Binned surface-area split; any tree gives the same nearest distance, so only speed depends on it.
use super::*;

const BINS: usize = 16;

// Float32 extrema with a spare lane, so each bound is one vector operation.
#[derive(Clone, Copy)]
pub(super) struct Extent {
    pub lo: [f32; 4],
    pub hi: [f32; 4],
}

impl Extent {
    pub const EMPTY: Self = Self {
        lo: [f32::INFINITY; 4],
        hi: [f32::NEG_INFINITY; 4],
    };

    pub fn merge(&mut self, other: &Self) {
        self.lo = from_fn(|i| {
            if other.lo[i] < self.lo[i] {
                other.lo[i]
            } else {
                self.lo[i]
            }
        });
        self.hi = from_fn(|i| {
            if other.hi[i] > self.hi[i] {
                other.hi[i]
            } else {
                self.hi[i]
            }
        });
    }

    fn area(&self) -> f64 {
        let [x, y, z]: V = from_fn(|i| (self.hi[i] as f64 - self.lo[i] as f64).max(0.));
        x * y + y * z + z * x
    }
}

// One face while splitting. Partitions move items, not vertices.
#[derive(Clone, Copy)]
pub(super) struct Item {
    pub extent: Extent,
    centre: V,
    pub face: u32,
}

impl Item {
    pub fn new(index: usize, face: &Face) -> Self {
        let mut extent = Extent::EMPTY;
        for &[x, y, z] in face {
            let p = [x, y, z, 0.];
            extent.merge(&Extent { lo: p, hi: p });
        }
        let sum: V = from_fn(|a| face[0][a] as f64 + face[1][a] as f64 + face[2][a] as f64);
        Self {
            extent,
            centre: sum.map(|v| v / 3.),
            face: index as u32,
        }
    }
}

#[derive(Clone, Copy)]
struct Bin {
    extent: Extent,
    count: usize,
}

pub(super) fn split(items: &mut [Item], extent: &Extent) -> Option<usize> {
    if items.len() <= 4 {
        return None;
    }
    let mut best: Option<(f64, usize, f64)> = None;
    for axis in 0..3 {
        let (mut c0, mut c1) = (f64::INFINITY, f64::NEG_INFINITY);
        for item in items.iter() {
            c0 = c0.min(item.centre[axis]);
            c1 = c1.max(item.centre[axis]);
        }
        if c1 <= c0 {
            continue;
        }
        let (cost, at) = axis_cost(items, axis, c0, c1);
        if cost.is_finite() && best.is_none_or(|(c, _, _)| cost < c) {
            best = Some((cost, axis, at));
        }
    }
    let leaf = extent.area() * items.len() as f64;
    let (cost, axis, at) = best?;
    if cost >= leaf && items.len() <= 16 {
        return None;
    }
    let mut mid = 0;
    for i in 0..items.len() {
        if items[i].centre[axis] < at {
            items.swap(i, mid);
            mid += 1;
        }
    }
    (mid > 0 && mid < items.len()).then_some(mid)
}

fn axis_cost(items: &[Item], axis: usize, c0: f64, c1: f64) -> (f64, f64) {
    let empty = Bin {
        extent: Extent::EMPTY,
        count: 0,
    };
    let mut bins = [empty; BINS];
    for item in items {
        let at = ((item.centre[axis] - c0) / (c1 - c0) * BINS as f64) as usize;
        let bin = &mut bins[at.min(BINS - 1)];
        bin.extent.merge(&item.extent);
        bin.count += 1;
    }
    // An empty bin leaves both sides, and so the cost, as they were.
    let mut right = [(0., 0); BINS];
    let mut side = empty;
    for b in (1..BINS).rev() {
        right[b] = right[(b + 1).min(BINS - 1)];
        if bins[b].count > 0 {
            side.extent.merge(&bins[b].extent);
            side.count += bins[b].count;
            right[b] = (side.extent.area(), side.count);
        }
    }
    let mut best = (f64::INFINITY, 0.);
    let mut side = empty;
    for b in 1..BINS {
        if bins[b - 1].count == 0 {
            continue;
        }
        side.extent.merge(&bins[b - 1].extent);
        side.count += bins[b - 1].count;
        let cost = side.extent.area() * side.count as f64 + right[b].0 * right[b].1 as f64;
        if right[b].1 > 0 && cost < best.0 {
            best = (cost, c0 + (c1 - c0) * b as f64 / BINS as f64);
        }
    }
    best
}
