// Banded visibility passes. Test coverage and alpha in primitive order, then
// sample finishes, vertex colours and normals only at the final visible hits.
use super::*;

#[derive(Clone, Copy, Default)]
struct Hit {
    part: u32,
    face: u32,
    weights: V,
}

struct Band<'a> {
    camera: &'a Camera,
    first: usize,
    end: usize,
    depth: Vec<f64>,
    hits: Vec<Hit>,
}

pub(super) fn render(parts: &[Part], c: &Camera, shadow: bool, split: bool) -> Vec<Pixel> {
    let mut pixels = vec![Pixel::default(); c.w * c.h];
    if shadow {
        draw::<true>(parts, c, 0, &mut pixels);
    } else if split {
        let mid = c.h / 2;
        let (top, bottom) = pixels.split_at_mut(mid * c.w);
        std::thread::scope(|scope| {
            scope.spawn(move || draw::<false>(parts, c, 0, top));
            draw::<false>(parts, c, mid, bottom);
        });
    } else {
        draw::<false>(parts, c, 0, &mut pixels);
    }
    pixels
}

fn draw<const SHADOW: bool>(parts: &[Part], c: &Camera, first: usize, pixels: &mut [Pixel]) {
    let mut band = Band {
        camera: c,
        first,
        end: first + pixels.len() / c.w,
        depth: vec![c.far; pixels.len()],
        hits: vec![Hit::default(); if SHADOW { 0 } else { pixels.len() }],
    };
    let mut points: Vec<V> = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        if SHADOW && part.blend != 0 {
            continue;
        }
        points.clear();
        points.extend(part.points.iter().map(|&p| project(sub(p, c.eye), c.basis)));
        if schedule::outside(c, &points, first, band.end) {
            continue;
        }
        for (j, &ids) in part.faces.iter().enumerate() {
            let face = ids.map(|i| points[i]);
            // Input is bounded to 256 MiB with at most a million faces per part.
            let hit = Hit {
                part: index as u32,
                face: j as u32,
                ..Hit::default()
            };
            band.triangle::<SHADOW>(part, ids, face, hit, pixels);
        }
    }
    resolve_band(parts, &band, pixels, SHADOW);
}

fn resolve_band(parts: &[Part], band: &Band<'_>, pixels: &mut [Pixel], shadow: bool) {
    let c = band.camera;
    let mut previous = None;
    let mut footprint = None;
    for (i, pixel) in pixels.iter_mut().enumerate() {
        if pixel.id == 0 {
            continue;
        }
        pixel.code = math::round(16777215. * (band.depth[i] - c.near) / (c.far - c.near)) as u32;
        if !shadow {
            let hit = band.hits[i];
            let part = &parts[hit.part as usize];
            let key = (hit.part, hit.face);
            if previous != Some(key) {
                let ids = part.faces[hit.face as usize];
                footprint = if part.has_finish() {
                    let face = ids.map(|j| project(sub(part.points[j], c.eye), c.basis));
                    part.gradient(ids, face, c.step())
                        .map(|g| g.footprint([0., 0., 1.], 1.))
                } else {
                    None
                };
                previous = Some(key);
            }
            surface(c, part, hit, pixel, footprint);
        }
    }
}

// Until compositing, front and code hold the winning part and face indices.
// Reconstruct weights at the stored depth and reuse geometry across adjacent hits.
pub(super) fn resolve_room(parts: &[Part], pass: &mut Pass<'_>) {
    let c = pass.c;
    let focal = c.h as f64 / c.span;
    let mut previous = None;
    let mut face = [[0.; 3]; 3];
    let mut gradient = None;
    for (i, pixel) in pass.pixels.iter_mut().enumerate() {
        if pixel.id == 0 {
            continue;
        }
        let key = (pixel.front, pixel.code);
        let part = &parts[key.0 as usize];
        if previous != Some(key) {
            let ids = part.faces[key.1 as usize];
            face = ids.map(|j| project(sub(part.points[j], c.eye), c.basis));
            gradient = part.gradient(ids, face, c.step());
            previous = Some(key);
        }
        let u = (i % c.w) as f64 + 0.5 - c.w as f64 / 2.;
        let v = c.h as f64 / 2. - (pass.rows.start + i / c.w) as f64 - 0.5;
        let d = [u / focal, v / focal, 1.];
        let z = pass.depth[i];
        let hit = Hit {
            part: key.0,
            face: key.1,
            weights: weights(face, d, z).unwrap(),
        };
        pixel.code = math::round(16777215. * (z - c.near) / (c.far - c.near)) as u32;
        let footprint = gradient.as_ref().map(|g| g.footprint(d, z));
        surface(c, part, hit, pixel, footprint);
    }
}

fn surface(
    c: &Camera,
    part: &Part,
    hit: Hit,
    pixel: &mut Pixel,
    footprint: Option<finish::Footprint>,
) {
    let ids = part.faces[hit.face as usize];
    let rgba = if let Some(filter) = footprint {
        part.filtered(ids, hit.weights, filter)
    } else {
        part.colour(ids, hit.weights)
    };
    pixel.front = part.id;
    pixel.rgb = from_fn(|k| rgba[k] as u8);
    pixel.normal = part.normal(ids, hit.weights, c.basis);
    pixel.planting = part.planting();
}

impl Band<'_> {
    fn triangle<const SHADOW: bool>(
        &mut self,
        part: &Part,
        ids: [usize; 3],
        face: Face,
        hit: Hit,
        pixels: &mut [Pixel],
    ) {
        let c = self.camera;
        let [x0, y0, x1, y1] = bounds(c, face);
        let start = y0.max(self.first);
        let end = y1.min(self.end);
        let [a, b, d] = face;
        let area = edge(a, b, d[0], d[1]);
        if x0 >= x1 || start >= end || area == 0. {
            return;
        }
        for y in start..end {
            let v = (c.h as f64 / 2. - y as f64 - 0.5) * c.step();
            let row = (y - self.first) * c.w;
            for x in x0..x1 {
                let i = row + x;
                let u = (x as f64 + 0.5 - c.w as f64 / 2.) * c.step();
                let Some(w) = coverage(face, area, u, v) else {
                    continue;
                };
                let z = a[2] + w[1] * (b[2] - a[2]) + w[2] * (d[2] - a[2]);
                let limit = self.depth[i];
                if z < c.near || z > limit || (z == limit && pixels[i].id != 0) {
                    continue;
                }
                if clipped(c, part, ids, w)
                    || (part.cutoff >= 0. && part.alpha(ids, w) < part.cutoff)
                {
                    continue;
                }
                self.depth[i] = z;
                pixels[i].id = part.id;
                if !SHADOW {
                    self.hits[i] = Hit { weights: w, ..hit };
                }
            }
        }
    }
}

// Keep the reference division and tolerance even on shared edges.
#[inline]
fn coverage([a, b, c]: Face, area: f64, x: f64, y: f64) -> Option<V> {
    let u = edge(b, c, x, y) / area;
    if u < -1e-10 {
        return None;
    }
    let v = edge(c, a, x, y) / area;
    if v < -1e-10 {
        return None;
    }
    let w = edge(a, b, x, y) / area;
    (w >= -1e-10).then_some([u, v, w])
}
