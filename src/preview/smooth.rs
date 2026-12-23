// Nine-tap filter of the sky light across samples of one surface, along rows and then columns.
// Add one tap to a whole row at a time. Every sample still adds its taps in the same order.
use super::*;

struct Source<'a> {
    ids: Vec<u32>,
    normals: Vec<u32>,
    depth: &'a [f32],
    light: Vec<f32>,
}

#[derive(Default)]
struct Sums {
    light: Vec<f64>,
    weight: Vec<f64>,
    // One for a tap on the same surface, zero otherwise.
    same: Vec<f32>,
}

pub fn apply(c: &Camera, pixels: &[Pixel], depth: &[f32], values: &mut [f32], threads: usize) {
    let pack = |[x, y, z]: [u8; 3]| u32::from_le_bytes([x, y, z, 0]);
    let mut source = Source {
        ids: pixels.iter().map(|p| p.id).collect(),
        normals: pixels.iter().map(|p| pack(p.normal)).collect(),
        depth,
        light: vec![],
    };
    let step = math::round(c.h as f64 / 160.).max(1.) as usize;
    for down in [false, true] {
        source.light.clear();
        source.light.extend_from_slice(values);
        let mut rows: Vec<_> = values.chunks_mut(c.w).collect();
        with_scratch(&mut rows, threads, |sums: &mut Sums, y, row| {
            let start = y * c.w;
            sums.reset(&source.light[start..start + c.w]);
            for k in -4..=4_isize {
                let shift = k.unsigned_abs() * step;
                let (own, other, count) = match (down, k) {
                    (_, 0) => continue,
                    (true, _) if k < 0 && shift <= y => (0, start - shift * c.w, c.w),
                    (true, _) if k > 0 && y + shift < c.h => (0, start + shift * c.w, c.w),
                    (false, _) if k < 0 && shift < c.w => (shift, start, c.w - shift),
                    (false, _) if k > 0 && shift < c.w => (0, start + shift, c.w - shift),
                    _ => continue,
                };
                let weight = 1. - k.abs() as f64 / 5.;
                source.tap(sums, own, start + own, other, count, weight);
            }
            for ((out, light), weight) in row.iter_mut().zip(&sums.light).zip(&sums.weight) {
                *out = (light / weight) as f32;
            }
        });
    }
}

impl Sums {
    fn reset(&mut self, light: &[f32]) {
        self.light.clear();
        self.light.extend(light.iter().map(|&v| v as f64));
        self.weight.clear();
        self.weight.resize(light.len(), 1.);
    }
}

impl Source<'_> {
    // Add `count` samples from `b` to the sums from column `x`, whose own samples start at `a`.
    // A sample of another surface has weight zero, and adding that zero changes no bit.
    fn tap(&self, sums: &mut Sums, x: usize, a: usize, b: usize, count: usize, scale: f64) {
        let (own, other) = (a..a + count, b..b + count);
        let ids = self.ids[own.clone()].iter().zip(&self.ids[other.clone()]);
        let normals = self.normals[own.clone()]
            .iter()
            .zip(&self.normals[other.clone()]);
        sums.same.clear();
        sums.same.extend(ids.zip(normals).map(|((p, q), (&m, &n))| {
            let near = (p == q) & (turn(m, n) <= 24);
            near as u32 as f32
        }));
        let depths = self.depth[own].iter().zip(&self.depth[other.clone()]);
        let taps = depths.zip(&self.light[other]).zip(&sums.same);
        let weights = &mut sums.weight[x..x + count];
        let totals = sums.light[x..x + count].iter_mut().zip(weights);
        for ((light, weight), (((&near, &far), &value), &same)) in totals.zip(taps) {
            let dz = (far as f64 - near as f64) / 0.3;
            let w = scale / (1. + dz * dz) * same as f64;
            *light += value as f64 * w;
            *weight += w;
        }
    }
}

// Sum of the differences between the encoded normal components.
#[inline]
fn turn(a: u32, b: u32) -> u32 {
    let part = |shift: u32| (a >> shift & 255).abs_diff(b >> shift & 255);
    part(0) + part(8) + part(16)
}

#[test]
fn rows_match_taps_gathered_per_sample() {
    let camera = Camera::read(&serde_json::json!({
        "position":[0,0,2],"target":[0,0,0],"up":[0,1,0],"width":37,"height":240,
        "nearM":1,"farM":3,"verticalFovDeg":80,"projection":"perspective"
    }))
    .unwrap();
    let mut seed = 0x51f1_5eed_u32;
    let mut next = |n: u32| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) % n
    };
    let mut pixels = vec![Pixel::default(); 37 * 240];
    let mut depth = vec![0.; pixels.len()];
    let mut light = vec![0.; pixels.len()];
    for i in 0..pixels.len() {
        pixels[i].id = 1 + (next(8) == 0) as u32;
        pixels[i].normal = from_fn(|_| 100 + next(15) as u8);
        depth[i] = 1. + next(1000) as f32 / 1000.;
        light[i] = next(1000) as f32 / 400.;
    }
    // Two samples per tap at this height.
    let gather = |light: &[f32], x: isize, y: isize, (dx, dy): (isize, isize)| {
        let i = (y * 37 + x) as usize;
        let (mut sum, mut weight) = (light[i] as f64, 1.);
        for k in (-4..=4_isize).filter(|&k| k != 0) {
            let (u, v) = (x + 2 * k * dx, y + 2 * k * dy);
            if !(0..37).contains(&u) || !(0..240).contains(&v) {
                continue;
            }
            let j = (v * 37 + u) as usize;
            let turn: u32 = (0..3)
                .map(|a| pixels[i].normal[a].abs_diff(pixels[j].normal[a]) as u32)
                .sum();
            if pixels[i].id == pixels[j].id && turn <= 24 {
                let dz = (depth[j] as f64 - depth[i] as f64) / 0.3;
                let w = (1. - k.abs() as f64 / 5.) / (1. + dz * dz);
                sum += light[j] as f64 * w;
                weight += w;
            }
        }
        (sum / weight) as f32
    };
    let mut expected = light.clone();
    for direction in [(1, 0), (0, 1)] {
        let source = expected.clone();
        for (i, out) in expected.iter_mut().enumerate() {
            *out = gather(&source, i as isize % 37, i as isize / 37, direction);
        }
    }
    for threads in [1, 3] {
        let mut values = light.clone();
        apply(&camera, &pixels, &depth, &mut values, threads);
        assert_eq!(values, expected);
    }
}
