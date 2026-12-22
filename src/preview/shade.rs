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
    let dirs = [
        (1., 0.),
        (-1., 0.),
        (0., 1.),
        (0., -1.),
        (0.7, 0.7),
        (-0.7, 0.7),
        (0.7, -0.7),
        (-0.7, -0.7),
    ];
    for (dx, dy) in dirs {
        let u = (i % c.w) as isize + math::round(dx * radius) as isize;
        let v = (i / c.w) as isize + math::round(dy * radius) as isize;
        let Some(j) = index(c, u, v) else { continue };
        if pixels[j].id == 0 {
            continue;
        }
        let projected = if c.room { depth[j] as f64 / z } else { 1. };
        let (a, b) = c.xy(j);
        let delta = [
            (a * projected - x) * step,
            (b * projected - y) * step,
            z - depth[j] as f64,
        ];
        let length = hypot(delta);
        if !(0.001..=0.55).contains(&length) {
            continue;
        }
        occ += (dot(pixels[i].n(), delta) / length - 0.06).max(0.) * (1. - length / 0.55);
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
    fn visibility<const REPORT: bool>(&self, i: usize) -> (f64, f64) {
        let c = self.view;
        if self.view.cut.is_some() {
            return (1., 0.);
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
        let mut same = 0.;
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let blocked = index(l, u.saturating_add(dx), v.saturating_add(dy)).is_some_and(|j| {
                let p = &self.shadow[j];
                let blocked = p.id != 0 && d > l.depth(p) + 2. * l.step();
                if REPORT && blocked && p.id == self.pixels[i].id {
                    same += 0.25;
                }
                blocked
            });
            if !blocked {
                lit += 0.25;
            }
        }
        (lit, same)
    }

    fn sun(&self) -> V {
        let [x, y, z] = project(mul(self.light.axes[2], -1.), self.view.axes);
        [x, y, -z]
    }

    // Same entity includes neighbouring cards, so it is an upper bound on self-shadow.
    pub fn report(&self, cutout: bool) {
        let light = self.sun();
        let mut count = 0usize;
        let mut away = 0usize;
        let mut back = 0usize;
        let mut blocked = 0.;
        let mut same = 0.;
        let mut lost = 0.;
        for (i, p) in self
            .pixels
            .iter()
            .enumerate()
            .filter(|(_, p)| p.planting && p.cutout == cutout)
        {
            let cosine = dot(light, p.n());
            let (x, y) = self.view.xy(i);
            let scale = if self.view.room { self.view.step() } else { 0. };
            let eye = [-x * scale, -y * scale, 1.];
            let (visibility, entity) = self.visibility::<true>(i);
            count += 1;
            away += (cosine < 0.) as usize;
            back += (dot(eye, p.n()) < 0.) as usize;
            blocked += 1. - visibility;
            same += entity;
            lost += visibility * (-cosine).max(0.);
        }
        eprintln!(
            "plant cutout={cutout} samples={count} away_sun={away} away_eye={back} blocked={blocked} \
             same_entity={same} lost_visible_cosine={lost:.3}"
        );
    }
    fn intensity(&self, i: usize, depth: &[f32], light: V) -> f64 {
        let diffuse = self.sky.map_or(0.68, |s| s[i] as f64);
        let gain = if self.view.room { 1.15 } else { 0.4 };
        let pixel = &self.pixels[i];
        let cosine = dot(light, pixel.n());
        let incidence = cosine.max(0.);
        diffuse * contact(self.view, self.pixels, depth, i)
            + gain * self.visibility::<false>(i).0 * incidence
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
