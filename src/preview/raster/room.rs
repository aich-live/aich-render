// Perspective visibility. Find the nearest opaque hit of every sample first, then
// sample finishes, vertex colours and normals once per visible hit.
use super::deferred::{surface, Hit};
use super::*;

#[inline]
pub(super) fn nearer(face: Face, d: V, near: f64, limit: f64) -> Option<f64> {
    // three's Ray.at with a zero origin and a unit z direction: the point's z equals t.
    intersect(face, [0.; 3], d).filter(|&z| !(z < near || z >= limit))
}
// Without barycentric weights at any point, such a face never enters a perspective image.
pub(super) fn flattened([a, b, c]: Face) -> bool {
    let (u, v) = (sub(c, a), sub(b, a));
    let ab = dot(u, v);
    dot(u, u) * dot(v, v) - ab * ab == 0.
}
pub(super) fn weights(face: Face, d: V, z: f64) -> Option<V> {
    let [a, b, c] = face;
    let p = sub(mul(d, z), a);
    let u = sub(c, a);
    let v = sub(b, a);
    let (aa, ab, bb) = (dot(u, u), dot(u, v), dot(v, v));
    let det = aa * bb - ab * ab;
    if det == 0. {
        return None;
    }
    let x = (bb * dot(u, p) - ab * dot(v, p)) * (1. / det);
    let y = (aa * dot(v, p) - ab * dot(u, p)) * (1. / det);
    Some([1. - x - y, y, x])
}
impl Pass<'_> {
    // A face of constant alpha that hides everything behind it needs no weights yet.
    pub(super) fn solid(
        &mut self,
        part: &Part,
        key: (u32, u32),
        face: Face,
        [x0, y0, x1, y1]: [usize; 4],
    ) {
        let c = self.c;
        let scan = Scan::new(c, &face, x0..x1);
        for y in y0..y1 {
            let v = c.h as f64 / 2. - y as f64 - 0.5;
            for x in scan.row(v) {
                let i = (y - self.rows.start) * c.w + x;
                let u = x as f64 + 0.5 - c.w as f64 / 2.;
                let d = [u / scan.focal, v / scan.focal, 1.];
                if let Some(z) = nearer(face, d, c.near, self.depth[i]) {
                    self.win(part, key, i, z);
                }
            }
        }
    }
    // Only translucent layers still require immediate colour sampling.
    pub(super) fn defer(
        &mut self,
        part: &Part,
        ids: [usize; 3],
        key: (u32, u32),
        i: usize,
        z: f64,
        w: V,
    ) -> bool {
        let alpha = part.camera_alpha(ids, w);
        if alpha < part.cutoff {
            return true;
        }
        if part.blend != 0 && alpha < 1. {
            return false;
        }
        self.win(part, key, i, z);
        true
    }
    pub(super) fn win(&mut self, part: &Part, key: (u32, u32), i: usize, z: f64) {
        self.depth[i] = z;
        let pixel = &mut self.pixels[i];
        pixel.id = part.id;
        (pixel.front, pixel.code) = key;
    }
}

// Until compositing, front and code hold the winning part and face indices.
// Reconstruct weights at the stored depth and reuse geometry across adjacent hits.
pub(super) fn resolve(parts: &[Part], pass: &mut Pass<'_>) {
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
