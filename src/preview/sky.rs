// Share sky probes in first-hit order before distributing independent cells.
// Round irradiance and depth at the same Float32 boundaries as the preview.
use super::*;
use std::{collections::HashMap, f64::consts::PI};
fn directions(cells: usize, pixels: usize) -> Vec<Vec<tree::Direction>> {
    let budget = 1000000.max(6 * pixels);
    let (phases, len) = if cells <= 28000 || cells * 128 <= budget {
        (1, 128)
    } else {
        (8, 2 * (budget / (2 * cells)))
    };
    (0..phases)
        .map(|phase| {
            (0..len)
                .map(|i| {
                    let y = 1. - 2. * (i as f64 + 0.5) / len as f64;
                    let angle = i as f64 * PI * (3. - 5.0_f64.sqrt()) + phase as f64 * PI / 4.;
                    let h = (1. - y * y).sqrt();
                    let (s, c) = math::trig(angle);
                    tree::Direction::new([h * c, y, h * s])
                })
                .collect()
        })
        .collect()
}
fn probe(
    tree: &tree::Tree,
    (p, n): (V, V),
    dirs: &[tree::Direction],
    stack: &mut tree::Stack,
) -> f32 {
    let origin = add(p, mul(n, 0.001));
    let mut light = 0.;
    let mut weight = 0.;
    for dir in dirs {
        let d = dir.d;
        let cosine = dot(n, d);
        if cosine <= 0. {
            continue;
        }
        let distance = tree.trace(origin, dir, stack);
        let radiance = if distance.is_finite() {
            let bounce = 0.16 + 0.65 * d[1].max(0.);
            bounce * (0.18 + 0.82 * (1. - math::exp(-distance / 0.8)))
        } else if d[1] >= 0. {
            2.5 + d[1]
        } else {
            0.45
        };
        light += cosine * radiance;
        weight += cosine;
    }
    (light / weight) as f32
}
pub fn sample(tree: &tree::Tree, c: &Camera, pixels: &[Pixel], threads: usize) -> Vec<f32> {
    let mut cache = HashMap::new();
    let mut probes = vec![];
    let mut cells = vec![0; pixels.len()];
    let mut depth = vec![0.; pixels.len()];
    for (i, pixel) in pixels.iter().enumerate() {
        if pixel.id == 0 {
            continue;
        }
        let z = c.depth(pixel);
        depth[i] = z as f32;
        let (x, y) = c.xy(i);
        let p = world([x * c.step() * z, y * c.step() * z, z], c.basis, c.eye);
        let [a, b, d] = pixel.n();
        let n = unit(world([a, b, -d], c.basis, [0.; 3]));
        let key = (
            p.map(|v| (v * 12.).floor() as i32),
            n.map(|v| math::round(v * 10.) as i32),
        );
        cells[i] = *cache.entry(key).or_insert_with(|| {
            probes.push((p, n));
            probes.len() - 1
        });
    }
    drop(cache);
    let dirs = directions(probes.len(), pixels.len());
    let mut samples = vec![0.; probes.len()];
    with_scratch(&mut samples, threads, |stack, i| {
        probe(tree, probes[i], &dirs[i % dirs.len()], stack)
    });
    let mut values: Vec<_> = cells
        .iter()
        .map(|&j| samples.get(j).copied().unwrap_or(0.))
        .collect();
    smooth(c, pixels, &depth, &mut values, threads);
    values
}
fn smooth(c: &Camera, pixels: &[Pixel], depth: &[f32], values: &mut [f32], threads: usize) {
    let step = math::round(c.h as f64 / 160.).max(1.) as isize;
    for stride in [1, c.w] {
        let src = values.to_vec();
        parallel(values, threads, |i| {
            filter(
                i,
                pixels,
                &src,
                depth,
                step * stride as isize,
                if stride == 1 { c.w } else { pixels.len() },
            )
        });
    }
}
fn filter(
    i: usize,
    pixels: &[Pixel],
    src: &[f32],
    depth: &[f32],
    step: isize,
    width: usize,
) -> f32 {
    let p = &pixels[i];
    if p.id == 0 {
        return 0.;
    }
    let mut sum = src[i] as f64;
    let mut weight = 1.;
    for k in -4..=4 {
        let j = (i as isize + k * step) as usize;
        if k == 0 || j >= pixels.len() || i / width != j / width || pixels[j].id != p.id {
            continue;
        }
        let delta: u32 = (0..3)
            .map(|a| p.normal[a].abs_diff(pixels[j].normal[a]) as u32)
            .sum();
        if delta > 24 {
            continue;
        }
        let dz = (depth[j] as f64 - depth[i] as f64) / 0.3;
        let w = (1. - k.abs() as f64 / 5.) / (1. + dz * dz);
        sum += src[j] as f64 * w;
        weight += w;
    }
    (sum / weight) as f32
}
