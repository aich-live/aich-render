// Share sky probes in first-hit order before distributing independent cells.
// Round irradiance and depth at the same Float32 boundaries as the preview.
use super::*;
use std::{
    collections::HashMap,
    f64::consts::PI,
    hash::{BuildHasherDefault, Hasher},
};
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
fn radiance(distance: f64, up: f64) -> f64 {
    if distance.is_finite() {
        let bounce = 0.16 + 0.65 * up.max(0.);
        bounce * (0.18 + 0.82 * (1. - math::exp(-distance / 0.8)))
    } else if up >= 0. {
        2.5 + up
    } else {
        0.45
    }
}

// Neighbouring probes see nearly the same faces along one direction, so trace a group per
// direction. Each probe still adds its directions in the same order.
const GROUP: usize = 128;

fn gather(
    tree: &tree::Tree,
    probes: &[(V, V)],
    phases: &[Vec<tree::Direction>],
    stack: &mut tree::Stack,
    out: &mut [f32],
) {
    let origins: Vec<_> = probes
        .iter()
        .map(|&(p, n)| tree::Origin::new(add(p, mul(n, 0.001))))
        .collect();
    let mut sums = vec![(0., 0.); probes.len()];
    for (phase, dirs) in phases.iter().enumerate() {
        for dir in dirs {
            for i in (phase..probes.len()).step_by(phases.len()) {
                let cosine = dot(probes[i].1, dir.d);
                if cosine <= 0. {
                    continue;
                }
                let distance = tree.trace(&origins[i], dir, stack);
                sums[i].0 += cosine * radiance(distance, dir.d[1]);
                sums[i].1 += cosine;
            }
        }
    }
    for (out, (light, weight)) in out.iter_mut().zip(sums) {
        *out = (light / weight) as f32;
    }
}

// Mix whole words: the cell keys are small integers and need no protection against collisions.
#[derive(Default)]
struct Mixer(u64);
impl Hasher for Mixer {
    fn write(&mut self, bytes: &[u8]) {
        for word in bytes.chunks(4) {
            let word = word.iter().rev().fold(0, |w, &b| w << 8 | b as u64);
            self.0 = (self.0.rotate_left(26) ^ word).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
    }
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 32
    }
}
type Key = ([i32; 3], [i32; 3]);

// Probes in first-hit order and the probe of every sample. Backdrop samples keep index zero.
fn cells(c: &Camera, pixels: &[Pixel]) -> (Vec<(V, V)>, Vec<u32>, Vec<f32>) {
    let mut cache: HashMap<Key, u32, BuildHasherDefault<Mixer>> = HashMap::default();
    let mut probes = vec![];
    let mut cells = vec![0; pixels.len()];
    let mut depth = vec![0.; pixels.len()];
    let step = c.step();
    let mut facing = ([0; 3], [0.; 3], [0; 3]);
    let mut last: Option<(Key, u32)> = None;
    for (i, pixel) in pixels.iter().enumerate() {
        if pixel.id == 0 {
            continue;
        }
        let z = c.depth(pixel);
        depth[i] = z as f32;
        let (x, y) = c.xy(i);
        let p = world([x * step * z, y * step * z, z], c.basis, c.eye);
        if last.is_none() || facing.0 != pixel.normal {
            let [a, b, d] = pixel.n();
            let n = unit(world([a, b, -d], c.basis, [0.; 3]));
            facing = (pixel.normal, n, n.map(|v| math::round(v * 10.) as i32));
        }
        let key = (p.map(|v| (v * 12.).floor() as i32), facing.2);
        cells[i] = match last {
            Some((previous, cell)) if previous == key => cell,
            _ => *cache.entry(key).or_insert_with(|| {
                probes.push((p, facing.1));
                probes.len() as u32 - 1
            }),
        };
        last = Some((key, cells[i]));
    }
    (probes, cells, depth)
}
pub fn sample(tree: tree::Tree, c: &Camera, pixels: &[Pixel], threads: usize) -> Vec<f32> {
    let (probes, cells, depth) = cells(c, pixels);
    let dirs = directions(probes.len(), pixels.len());
    let mut samples = vec![0.; probes.len()];
    // Groups start at a multiple of the number of phases.
    let mut groups: Vec<_> = samples
        .chunks_mut(GROUP)
        .zip(probes.chunks(GROUP))
        .collect();
    with_scratch(&mut groups, threads, |stack, _, (out, probes)| {
        gather(&tree, probes, &dirs, stack, out)
    });
    drop(groups);
    // Free the scene before the filter needs its buffers.
    drop((tree, probes));
    let mut values: Vec<_> = cells
        .iter()
        .map(|&j| samples.get(j as usize).copied().unwrap_or(0.))
        .collect();
    drop(cells);
    smooth::apply(c, pixels, &depth, &mut values, threads);
    values
}
