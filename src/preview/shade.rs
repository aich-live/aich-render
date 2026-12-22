// Direct visibility and contact shading operate on quantized surface buffers.
// Tone-map each subpixel before compositing glazing and averaging display levels.
use super::*;
pub struct Pass<'a> {
    pub view: &'a Camera,
    pub light: &'a Camera,
    pub pixels: &'a [Pixel],
    pub shadow: &'a [Pixel],
    pub sky: Option<&'a [f32]>,
}
fn index(c: &Camera, x: isize, y: isize) -> Option<usize> {
    ((x as usize) < c.w && (y as usize) < c.h).then(|| y as usize * c.w + x as usize)
}
pub(super) fn contact(c: &Camera, pixels: &[Pixel], depth: &[f32], i: usize) -> f64 {
    let z = depth[i] as f64;
    let step = (if c.room { z } else { 1. }) * c.span / c.h as f64;
    let radius = (0.18 / step).clamp(2., 28.);
    let (x, y) = c.xy(i);
    let mut occ = 0.;
    let normal = pixels[i].n();
    let col = (i % c.w) as isize;
    let row = (i / c.w) as isize;
    // Round both signs independently because half ties go toward positive infinity.
    let pos = math::round(radius) as isize;
    let neg = math::round(-radius) as isize;
    let a = math::round(0.7 * radius) as isize;
    let b = math::round(-0.7 * radius) as isize;
    let dirs = [
        (pos, 0),
        (neg, 0),
        (0, pos),
        (0, neg),
        (a, a),
        (b, a),
        (a, b),
        (b, b),
    ];
    for (dx, dy) in dirs {
        let u = col + dx;
        let v = row + dy;
        let Some(j) = index(c, u, v) else { continue };
        if pixels[j].id == 0 {
            continue;
        }
        let projected = if c.room { depth[j] as f64 / z } else { 1. };
        // Camera coordinates are exact half-integers at every supported size.
        let a = x + dx as f64;
        let b = y - dy as f64;
        let delta = [
            (a * projected - x) * step,
            (b * projected - y) * step,
            z - depth[j] as f64,
        ];
        let facing = dot(normal, delta);
        // The largest component bounds length from below. Use half the angular
        // cutoff so rounding near the threshold still takes the full calculation.
        let largest = delta[0].abs().max(delta[1].abs()).max(delta[2].abs());
        if facing <= 0.03 * largest {
            continue;
        }
        let length = hypot(delta);
        if !(0.001..=0.55).contains(&length) {
            continue;
        }
        occ += (facing / length - 0.06).max(0.) * (1. - length / 0.55);
    }
    (1. - (occ / 8. * 1.35).min(0.34)) as f32 as f64
}
pub(super) fn depths(c: &Camera, pixels: &[Pixel]) -> Vec<f32> {
    let scale = (c.far - c.near) / 16777215.;
    pixels
        .iter()
        .map(|p| (c.near + p.code as f64 * scale) as f32)
        .collect()
}
impl Pass<'_> {
    fn visibility(&self, i: usize) -> f64 {
        let c = self.view;
        if self.view.cut.is_some() {
            return 1.;
        }
        let l = self.light;
        let z = c.depth(&self.pixels[i]);
        let step = if c.room { c.step() * z } else { c.step() };
        let (x, y) = c.xy(i);
        let p = world([x * step, y * step, z], c.axes, c.eye);
        let [a, b, d] = project(sub(p, l.eye), l.axes);
        let u = (a / l.step() + l.w as f64 / 2.).floor() as isize;
        let v = (l.h as f64 / 2. - b / l.step()).floor() as isize;
        let mut lit = 0.;
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let blocked = index(l, u.saturating_add(dx), v.saturating_add(dy)).is_some_and(|j| {
                let p = &self.shadow[j];
                p.id != 0 && d > l.depth(p) + 2. * l.step()
            });
            if !blocked {
                lit += 0.25;
            }
        }
        lit
    }

    fn sun(&self) -> V {
        let [x, y, z] = project(mul(self.light.axes[2], -1.), self.view.axes);
        [x, y, -z]
    }

    fn intensity(&self, i: usize, depth: &[f32], light: V) -> f64 {
        let diffuse = self.sky.map_or(0.68, |s| s[i] as f64);
        let gain = if self.view.room { 1.15 } else { 0.4 };
        let pixel = &self.pixels[i];
        let cosine = dot(light, pixel.n());
        let ambient = diffuse * contact(self.view, self.pixels, depth, i);
        if cosine <= 0. {
            return ambient;
        }
        ambient + gain * self.visibility(i) * cosine.max(0.)
    }
    pub fn resolve(&self, w: usize, h: usize, threads: usize) -> Vec<[u8; 4]> {
        let c = self.view;
        let depth = depths(c, self.pixels);
        let linear: [f64; 256] = from_fn(|i| mesh::linear(i as u8));
        let display: Vec<_> = (0..=4096).map(|i| mesh::srgb(i as f64 / 4096.)).collect();
        let light = self.sun();
        let scale = c.w / w;
        let mut out = vec![[0; 4]; w * h];
        parallel(&mut out, threads, |i| {
            let mut rgb = [0.; 3];
            let start = scale * ((i / w) * c.w + i % w);
            for offset in [0, 1, c.w, c.w + 1].into_iter().take(scale * scale) {
                let j = start + offset;
                let p = &self.pixels[j];
                let intensity = if p.id != 0 {
                    self.intensity(j, &depth, light)
                } else {
                    0.
                };
                for k in 0..3 {
                    let r = linear[p.rgb[k] as usize] * intensity;
                    let tone = display[math::round(r.min(1.) * 4096.) as usize];
                    let value = if p.id == 0 {
                        [244., 242., 235.][k]
                    } else {
                        tone
                    };
                    rgb[k] += (value * (1. - p.glass[3] as f64) + p.glass[k] as f64).min(255.);
                }
            }
            let [r, g, b] = rgb.map(|v| math::round(v / (scale * scale) as f64) as u8);
            [r, g, b, 255]
        });
        out
    }
}
