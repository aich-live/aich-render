// Linear-light mipmaps for repeating greyscale finishes.
// Differentiate the hit on the triangle plane in camera space.
use super::*;
use std::sync::OnceLock;

pub struct Map(Vec<Vec<f32>>);

impl Map {
    pub fn new(bytes: &[u8], size: usize) -> Self {
        static LINEAR: OnceLock<[f32; 256]> = OnceLock::new();
        let table = LINEAR.get_or_init(|| from_fn(|i| mesh::linear(i as u8) as f32));
        let base: Vec<_> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| table[p[0] as usize])
            .collect();
        let mut levels = vec![base];
        let mut n = size;
        while n > 1 {
            let src = levels.last().unwrap();
            let mut next = Vec::with_capacity(n * n / 4);
            for y in (0..n).step_by(2) {
                for x in (0..n).step_by(2) {
                    let i = y * n + x;
                    next.push((src[i] + src[i + 1] + src[i + n] + src[i + n + 1]) * 0.25);
                }
            }
            levels.push(next);
            n /= 2;
        }
        Self(levels)
    }

    pub fn sample(&self, uv: [f64; 2], footprint: Footprint) -> usize {
        let last = self.0.len() - 1;
        let gain = if footprint.lod >= last as f64 {
            self.0[last][0] as f64
        } else {
            self.filtered(uv, footprint)
        };
        display(gain)
    }

    fn filtered(&self, uv: [f64; 2], Footprint { lod, taps, step }: Footprint) -> f64 {
        let i = lod as usize;
        let n = 1 << (self.0.len() - 1 - i);
        let blend = lod - i as f64;
        let read = |p| {
            let a = bilinear(&self.0[i], n, p);
            if blend == 0. {
                return a;
            }
            a + (bilinear(&self.0[i + 1], n / 2, p) - a) * blend
        };
        if taps == 1 {
            return read(uv);
        }
        let size = 1usize << (self.0.len() - 1);
        let stride = step.map(|x| x / size as f64);
        let mut sum = 0.;
        for k in 0..taps {
            let t = k as f64 - (taps - 1) as f64 * 0.5;
            sum += read(from_fn(|j| uv[j] + t * stride[j]));
        }
        sum / taps as f64
    }
}

fn display(gain: f64) -> usize {
    // Reuse the material's existing 256-entry tint table.
    static DISPLAY: OnceLock<Vec<usize>> = OnceLock::new();
    let table = DISPLAY.get_or_init(|| {
        (0..=8192)
            .map(|i| mesh::srgb(i as f64 / 8192.) as usize)
            .collect()
    });
    table[(gain * 8192.).round() as usize]
}

fn bilinear(src: &[f32], n: usize, uv: [f64; 2]) -> f64 {
    let [(x, u), (y, v)] = uv.map(|a| {
        let t = (a - a.floor()) * n as f64 + n as f64 - 0.5;
        (t as usize & (n - 1), t.fract())
    });
    let row = |j: usize| {
        let a = src[j * n + x] as f64;
        a + u * (src[j * n + ((x + 1) & (n - 1))] as f64 - a)
    };
    let a = row(y);
    a + v * (row((y + 1) & (n - 1)) - a)
}

pub enum Filter {
    Perspective(Gradient),
    Orthographic(Footprint),
}

pub struct Gradient {
    normal: V,
    axes: [V; 2],
}

impl Gradient {
    pub fn new([a, b, c]: [V; 3], uv: [[f64; 2]; 3], scale: f64) -> Self {
        let e = sub(b, a);
        let f = sub(c, a);
        let normal = cross(e, f);
        let k = scale / dot(normal, normal);
        let axes = from_fn(|i| {
            let x = mul(cross(f, normal), uv[1][i] - uv[0][i]);
            let y = mul(cross(normal, e), uv[2][i] - uv[0][i]);
            mul(add(x, y), k)
        });
        Self { normal, axes }
    }

    pub fn filter(self, perspective: bool) -> Filter {
        if perspective {
            Filter::Perspective(self)
        } else {
            Filter::Orthographic(self.footprint([0., 0., 1.], 1.))
        }
    }

    pub fn footprint(&self, d: V, depth: f64) -> Footprint {
        let inv = 1. / dot(self.normal, d);
        let [u, v] = self.axes.map(|g| sub(g, mul(self.normal, dot(g, d) * inv)));
        Footprint::new(u, v, depth)
    }
}

#[derive(Clone, Copy)]
pub struct Footprint {
    lod: f64,
    taps: usize,
    step: [f64; 2],
}

impl Footprint {
    fn new(u: V, v: V, depth: f64) -> Self {
        // The eigenvectors of J J^T live in texture space. Recover the
        // smaller singular value from the area to avoid cancellation.
        let a = u[0] * u[0] + u[1] * u[1];
        let b = u[0] * v[0] + u[1] * v[1];
        let c = v[0] * v[0] + v[1] * v[1];
        let delta = (a - c) * 0.5;
        let radius = (delta * delta + b * b).sqrt();
        let sigma = ((a + c) * 0.5 + radius).sqrt();
        let major = depth * sigma;
        if major <= 1. {
            return Self::single(1.);
        }
        if !major.is_finite() {
            return Self::single(2048.);
        }
        let area = (u[0] * v[1] - u[1] * v[0]).abs();
        let minor = (depth * (area / sigma)).max(1.);
        if radius == 0. || major <= 1.125 * minor {
            return Self::single(major);
        }
        // At the tap limit, widen each mip sample to cover the spacing.
        let taps = (major / minor).ceil().min(8.) as usize;
        let spacing = major / taps as f64;
        let axis = if delta >= 0. {
            [radius + delta, b]
        } else {
            [b, radius - delta]
        };
        let scale = spacing / (axis[0] * axis[0] + axis[1] * axis[1]).sqrt();
        Self {
            lod: math::log2(minor.max(spacing)),
            taps,
            step: axis.map(|x| x * scale),
        }
    }

    fn single(width: f64) -> Self {
        Self {
            lod: if width == 1. { 0. } else { math::log2(width) },
            taps: 1,
            step: [0.; 2],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taps_average_in_linear_light_across_repeat_boundary() {
        let mut bytes = Vec::new();
        for i in 0..16 {
            let b = if i % 4 == 3 { 255 } else { 0 };
            bytes.extend([b, b, b, 255]);
        }
        let map = Map::new(&bytes, 4);
        let f = Footprint::new([4., 0., 0.], [0., 1., 0.], 1.);
        assert_eq!(map.sample([0., 0.], f), mesh::srgb(0.25) as usize);
    }

    #[test]
    fn rotated_ellipse_uses_principal_axes() {
        // Symmetric Jacobian with eigenvalues 8 and 2 along the diagonals.
        let f = Footprint::new([5., -3., 0.], [-3., 5., 0.], 1.);
        assert_eq!(f.taps, 4);
        assert_eq!(f.lod, 1.);
        assert_eq!(f.step[0], -f.step[1]);
        assert!((f.step[0] - std::f64::consts::SQRT_2).abs() < 1e-12);
    }

    #[test]
    fn singular_footprint_covers_spacing_at_tap_limit() {
        let f = Footprint::new([0., 0., 0.], [0., 32., 0.], 1.);
        assert_eq!(f.taps, 8);
        assert_eq!(f.lod, 2.);
        assert_eq!(f.step, [0., 4.]);
    }
}
