// Linear-light mipmaps for repeating P2a greyscale finishes.
// Differentiate the hit on the triangle plane in camera space.
use super::*;
use std::sync::OnceLock;

pub struct Map(Vec<Vec<f32>>);

impl Map {
    pub fn new(bytes: &[u8], size: usize) -> Self {
        static LINEAR: OnceLock<[f32; 256]> = OnceLock::new();
        let table = LINEAR.get_or_init(|| from_fn(|i| mesh::linear(i as u8) as f32));
        let base: Vec<_> = bytes
            .chunks_exact(4)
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

    pub fn sample(&self, uv: [f64; 2], width: f64) -> usize {
        let lod = width.max(1.).log2().min((self.0.len() - 1) as f64);
        let i = lod as usize;
        let read = |j: usize| bilinear(&self.0[j], 1 << (self.0.len() - 1 - j), uv);
        let mut gain = read(i);
        if i + 1 < self.0.len() {
            gain += (read(i + 1) - gain) * (lod - i as f64);
        }
        // Reuse the material's existing 256-entry tint table.
        static DISPLAY: OnceLock<Vec<usize>> = OnceLock::new();
        let table = DISPLAY.get_or_init(|| {
            (0..=8192)
                .map(|i| mesh::srgb(i as f64 / 8192.) as usize)
                .collect()
        });
        table[(gain * 8192.).round() as usize]
    }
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

    pub fn width(&self, d: V, depth: f64) -> f64 {
        let inv = 1. / dot(self.normal, d);
        let [u, v] = self.axes.map(|g| sub(g, mul(self.normal, dot(g, d) * inv)));
        let length = |i: usize| u[i] * u[i] + v[i] * v[i];
        depth * length(0).max(length(1)).sqrt()
    }
}
