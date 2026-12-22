// Watertight ray-triangle test in the exact operation order of three.js 0.187 Ray.intersectTriangle
// (Woop, Benthin and Wald 2013), double-sided. Returns the ray parameter t.
use super::{Face, V};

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
