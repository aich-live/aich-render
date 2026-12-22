// Watertight ray-triangle test in the exact operation order of three.js 0.187 Ray.intersectTriangle
// (Woop, Benthin and Wald 2013), double-sided. Returns the ray parameter t.
use super::{Face, V};

// With Z dominant, each sheared X and each product with a fixed sheared Y
// is monotone along a scanline, including rounding. Bound the two products
// separately: a rounded difference need not be monotone.
#[inline]
fn excluded(face: &Face, y: V, left: f64, right: f64) -> bool {
    let x0 = face.map(|p| p[0] - left * p[2]);
    let x1 = face.map(|p| p[0] - right * p[2]);
    let mut negative = false;
    let mut positive = false;
    for (i, j) in [(2, 1), (0, 2), (1, 0)] {
        let a = x0[i] * y[j];
        let b = x1[i] * y[j];
        let c = x0[j] * y[i];
        let d = x1[j] * y[i];
        negative |= a.max(b) < c.min(d);
        positive |= a.min(b) > c.max(d);
    }
    negative && positive
}

const BLOCK: usize = 32;

pub(super) fn can_trim(face: &Face, width: usize) -> bool {
    // Keep all endpoint products finite for interval comparisons.
    width >= BLOCK && face.iter().flatten().all(|v| v.abs() < 1e150)
}

pub(super) fn span(
    face: &Face,
    mut range: std::ops::Range<usize>,
    center: f64,
    focal: f64,
    dy: f64,
) -> std::ops::Range<usize> {
    if !dy.is_finite() || dy.abs() >= 1. {
        return range;
    }
    let dx = |x: usize| (x as f64 + 0.5 - center) / focal;
    if !(dx(range.start).abs() < 1. && dx(range.end - 1).abs() < 1.) {
        return range;
    }
    let y = face.map(|p| p[1] - dy * p[2]);
    let outside = |start| excluded(face, y, dx(start), dx(start + BLOCK - 1));
    while range.len() >= BLOCK && outside(range.start) {
        range.start += BLOCK;
    }
    while range.len() >= BLOCK && outside(range.end - BLOCK) {
        range.end -= BLOCK;
    }
    range
}

#[test]
fn trimmed_rows_retain_every_ray_hit() {
    let mut skipped = 0;
    let mut hits = 0;
    for z in [-1., 0., 0.01, 1., 2.] {
        let face = [[-0.75, -0.5, 1.], [0.75, -0.5, 1.], [0., 0.5, z]];
        for face in [face, [face[1], face[0], face[2]]] {
            for row in -64..=64 {
                let dy = row as f64 / 64.;
                let keep = span(&face, 0..257, 128.5, 256., dy);
                skipped += 257 - keep.len();
                for x in 0..257 {
                    let d = [(x as f64 - 128.) / 256., dy, 1.];
                    if intersect(face, [0.; 3], d).is_some() {
                        hits += 1;
                        assert!(keep.contains(&x));
                    }
                }
            }
        }
    }
    assert!(skipped > 0 && hits > 0);
}

#[inline]
pub fn intersect(face: Face, o: V, d: V) -> Option<f64> {
    // Most perspective pixels have a fixed dominant axis. Expose constant
    // indices and unit divisor to the optimizer along this path.
    if d[2] == 1. && d[0].abs() < 1. && d[1].abs() < 1. {
        return Projection {
            axes: (2, 0, 1),
            scale: d,
        }
        .intersect(&face, o);
    }
    Projection::new(d).intersect(&face, o)
}

pub struct Projection {
    axes: (usize, usize, usize),
    scale: V,
}

impl Projection {
    #[inline]
    pub fn new(d: V) -> Self {
        let (x, y, z) = (d[0].abs(), d[1].abs(), d[2].abs());
        // (kz, kx, ky): the largest direction axis and the other two, swapped when kz is negative.
        let (kz, kx, ky) = if x >= y && x >= z {
            if d[0] >= 0. {
                (0, 1, 2)
            } else {
                (0, 2, 1)
            }
        } else if y >= z {
            if d[1] >= 0. {
                (1, 2, 0)
            } else {
                (1, 0, 2)
            }
        } else if d[2] >= 0. {
            (2, 0, 1)
        } else {
            (2, 1, 0)
        };
        let dkz = d[kz];
        Self {
            axes: (kz, kx, ky),
            scale: if dkz == 0. {
                [0.; 3]
            } else {
                [d[kx] / dkz, d[ky] / dkz, 1. / dkz]
            },
        }
    }

    #[inline]
    pub fn intersect(&self, [a, b, c]: &Face, o: V) -> Option<f64> {
        let (kz, kx, ky) = self.axes;
        let [sx, sy, sz] = self.scale;
        if sz == 0. {
            return None;
        }
        // Index the stored vertices directly. Dynamic axes on translated
        // arrays would force three temporaries into addressable memory.
        let shear = |p: &V| {
            let z = p[kz] - o[kz];
            (p[kx] - o[kx] - sx * z, p[ky] - o[ky] - sy * z, z)
        };
        let (ax, ay, az) = shear(a);
        let (bx, by, bz) = shear(b);
        let (cx, cy, cz) = shear(c);
        let u = cx * by - cy * bx;
        let v = ax * cy - ay * cx;
        let w = bx * ay - by * ax;
        let negative = (u < 0.) | (v < 0.) | (w < 0.);
        let positive = (u > 0.) | (v > 0.) | (w > 0.);
        if negative & positive {
            return None;
        }
        let det = u + v + w;
        if det == 0. {
            return None;
        }
        let scaled = sz * (u * az + v * bz + w * cz);
        if if det > 0. { scaled < 0. } else { scaled > 0. } {
            return None;
        }
        Some(scaled / det)
    }
}
