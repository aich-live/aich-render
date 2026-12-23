// Watertight ray-triangle test in the exact operation order of three.js 0.187 Ray.intersectTriangle
// (Woop, Benthin and Wald 2013), double-sided. Returns the ray parameter t.
use super::{cross, dot, Camera, Face, V};
use std::ops::Range;

// Edge values of `intersect` as planes over the image. With Z dominant each value is linear in
// the ray's x and y. `slack` bounds the rounding of both forms, at most 12 units in the last
// place of the summed product magnitudes, so a pixel outside the span always fails the sign test.
struct Edges {
    planes: [V; 3],
    slack: V,
    signs: [bool; 2],
}

// The columns of a face in each row. Ray x is (x + 0.5 - center) / focal.
pub(super) struct Scan {
    pub focal: f64,
    center: f64,
    columns: Range<usize>,
    edges: Option<Edges>,
}

impl Scan {
    pub fn new(c: &Camera, face: &Face, columns: Range<usize>) -> Self {
        // Testing a few pixels directly costs less than narrowing the row.
        let narrow = columns.len() < 4;
        Self {
            focal: c.h as f64 / c.span,
            center: c.w as f64 / 2.,
            edges: (c.room && !narrow).then(|| Edges::new(face)).flatten(),
            columns,
        }
    }

    pub fn row(&self, v: f64) -> Range<usize> {
        let dy = v / self.focal;
        let inside = |x: usize| self.ray(x).abs() < 1.;
        let Range { start, end } = self.columns;
        match &self.edges {
            Some(edges) if dy.abs() < 1. && inside(start) && inside(end - 1) => {
                self.span(edges, dy)
            }
            _ => start..end,
        }
    }

    fn ray(&self, x: usize) -> f64 {
        (x as f64 + 0.5 - self.center) / self.focal
    }

    fn span(&self, edges: &Edges, dy: f64) -> Range<usize> {
        let mut hull = self.columns.end..self.columns.start;
        for (sign, possible) in [1., -1.].into_iter().zip(edges.signs) {
            if !possible {
                continue;
            }
            // The conversion to pixels rounds by far less than this margin.
            let (lo, hi) = edges.limits(sign, dy);
            let first = (lo * self.focal + self.center - 0.5 - 1e-6).ceil() as usize;
            let last = ((hi * self.focal + self.center - 0.5 + 1e-6).floor() + 1.) as usize;
            let first = first.max(self.columns.start);
            let last = last.min(self.columns.end);
            if first < last {
                hull = hull.start.min(first)..hull.end.max(last);
            }
        }
        hull
    }
}

impl Edges {
    fn new(face: &Face) -> Option<Self> {
        // Keep every product finite.
        if !face.iter().flatten().all(|v| v.abs() < 1e75) {
            return None;
        }
        let [a, b, c] = *face;
        let pairs = [(c, b), (a, c), (b, a)];
        let planes = pairs.map(|(p, q)| cross(p, q));
        let slack = pairs.map(|(p, q)| {
            let [x, y] = [0, 1].map(|i| p[i].abs() + p[2].abs());
            let [u, v] = [0, 1].map(|i| q[i].abs() + q[2].abs());
            (x * v + y * u) * 2_f64.powi(-48) + f64::MIN_POSITIVE
        });
        // The volume has the sign of the determinant at every hit in front of the eye.
        let volume = dot(a, planes[0]);
        let mut bound = 0.;
        for (p, s) in face.iter().zip(slack) {
            bound += p.iter().map(|v| v.abs()).sum::<f64>() * s;
        }
        Some(Self {
            planes,
            slack,
            signs: [volume >= -bound, volume <= bound],
        })
    }

    // Ray x values where all three edge values can have the given sign or be zero.
    fn limits(&self, sign: f64, dy: f64) -> (f64, f64) {
        let (mut lo, mut hi) = (-1_f64, 1_f64);
        for ([x, y, z], slack) in self.planes.iter().zip(self.slack) {
            let rest = sign * (y * dy + z) + slack;
            let slope = sign * x;
            if slope > 0. {
                lo = lo.max(-rest / slope);
            } else if slope < 0. {
                hi = hi.min(-rest / slope);
            } else if rest < 0. {
                return (1., -1.);
            }
        }
        (lo, hi)
    }
}

#[test]
fn spans_retain_every_ray_hit() {
    let mut skipped = 0;
    let mut hits = 0;
    let sliver = [[-0.7, 0.1, 1.], [0.7, 0.1 + 1e-15, 1.], [0.7, 0.1, 1.]];
    let mut faces = vec![sliver, [[0., 0., 1.], [0.5, 0.25, 1.], [0.25, 0.125, 1.]]];
    for z in [-1., 0., 0.01, 1., 2.] {
        faces.push([[-0.75, -0.5, 1.], [0.75, -0.5, 1.], [0., 0.5, z]]);
        faces.push([[-0.75, -0.5, z], [0.75, 0.5, 1.], [0.5, 0.75, 3.]]);
        faces.push([[0.01, 0.3, 0.02], [30., -20., z], [-25., -20., 40.]]);
    }
    for face in faces {
        for face in [face, [face[1], face[0], face[2]]] {
            let scan = Scan {
                focal: 256.,
                center: 128.5,
                columns: 0..257,
                edges: Edges::new(&face),
            };
            for row in -64..=64 {
                let dy = row as f64 / 64.;
                let keep = scan.row(row as f64 * 4.);
                skipped += 257 - keep.len();
                for x in 0..257 {
                    let d = [(x as f64 - 128.) / 256., dy, 1.];
                    if intersect(face, [0.; 3], d).is_some() {
                        hits += 1;
                        assert!(keep.contains(&x), "{face:?} {row} {x} {keep:?}");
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

    // The dominant axis and the two others, then the shear along each and the scale.
    #[inline]
    pub fn parts(&self) -> ([usize; 3], V) {
        let (kz, kx, ky) = self.axes;
        ([kz, kx, ky], self.scale)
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
        self.parameter([u, v, w], [az, bz, cz])
    }

    // Finish the test for three edge values of one sign and the vertex depths.
    #[inline]
    pub fn parameter(&self, [u, v, w]: V, [az, bz, cz]: V) -> Option<f64> {
        let det = u + v + w;
        if det == 0. {
            return None;
        }
        let scaled = self.scale[2] * (u * az + v * bz + w * cz);
        if if det > 0. { scaled < 0. } else { scaled > 0. } {
            return None;
        }
        Some(scaled / det)
    }
}
