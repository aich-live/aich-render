// Traverse triangles in input order so equal-depth ties keep the first primitive.
// Perspective intersections use a clipped bounding polygon and the original face.
use super::*;
use finish::Filter;
mod deferred;
mod projection;
mod schedule;
pub use projection::{intersect, Projection};
pub use schedule::passes;
#[derive(Default, Clone, Copy)]
pub struct Pixel {
    pub id: u32,
    pub front: u32,
    pub code: u32,
    pub planting: bool,
    pub rgb: [u8; 3],
    pub normal: [u8; 3],
    pub glass: [f32; 4],
}
impl Pixel {
    pub fn n(&self) -> V {
        self.normal.map(|v| v as f64 / 127.5 - 1.)
    }
}
type Face = [V; 3];
type Layer = (usize, f64, [f64; 4], u32);

fn clipped(c: &Camera, part: &Part, ids: [usize; 3], weights: V) -> bool {
    c.cut
        .is_some_and(|y| dot(weights, ids.map(|i| part.points[i][1])) >= y)
}
struct Pass<'a> {
    c: &'a Camera,
    depth: Vec<f64>,
    pixels: Vec<Pixel>,
    layers: Vec<Layer>,
    shadow: bool,
    rows: std::ops::Range<usize>,
}
pub fn render(parts: &[Part], c: &Camera, shadow: bool) -> Vec<Pixel> {
    render_rows(parts, c, shadow, 0..c.h)
}
fn render_rows(
    parts: &[Part],
    c: &Camera,
    shadow: bool,
    rows: std::ops::Range<usize>,
) -> Vec<Pixel> {
    let mut pass = Pass {
        c,
        shadow,
        depth: vec![c.far; c.w * rows.len()],
        pixels: vec![Pixel::default(); c.w * rows.len()],
        layers: vec![],
        rows,
    };
    for (index, part) in parts.iter().enumerate() {
        if shadow && part.blend != 0 {
            continue;
        }
        let points: Vec<_> = part
            .points
            .iter()
            .map(|&p| project(sub(p, c.eye), c.basis))
            .collect();
        if pass.rows.len() != c.h && schedule::outside(c, &points, pass.rows.start, pass.rows.end) {
            continue;
        }
        for (j, &ids) in part.faces.iter().enumerate() {
            pass.draw(part, ids, ids.map(|i| points[i]), (index as u32, j as u32));
        }
    }
    if c.room && !shadow {
        deferred::resolve_room(parts, &mut pass);
    }
    // Stable far-to-near order leaves the last equal-depth pane in front.
    pass.layers.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (i, z, rgba, id) in pass.layers {
        if z >= pass.depth[i] {
            continue;
        }
        pass.pixels[i].front = id;
        let out = &mut pass.pixels[i].glass;
        let alpha = rgba[3];
        for k in 0..3 {
            out[k] = (out[k] as f64 * (1. - alpha) + rgba[k] * alpha) as f32;
        }
        out[3] = (alpha + out[3] as f64 * (1. - alpha)) as f32;
    }
    pass.pixels
}
fn bounds(c: &Camera, face: Face) -> [usize; 4] {
    let mut lo = [c.w as f64, c.h as f64];
    let mut hi = [0.0_f64; 2];
    let focal = c.h as f64 / c.span;
    let mut include = |[x, y, z]: V| {
        let screen = |x: f64| if c.room { focal * x / z } else { x / c.step() };
        let p = [c.w as f64 / 2. + screen(x), c.h as f64 / 2. - screen(y)];
        for j in 0..2 {
            lo[j] = lo[j].min(p[j]);
            hi[j] = hi[j].max(p[j]);
        }
    };
    for (i, b) in face.into_iter().enumerate() {
        let a = face[(i + 2) % 3];
        if c.room && (a[2] >= c.near) != (b[2] >= c.near) {
            include(add(a, mul(sub(b, a), (c.near - a[2]) / (b[2] - a[2]))));
        }
        if !c.room || b[2] >= c.near {
            include(b);
        }
    }
    [
        lo[0] as usize,
        lo[1] as usize,
        c.w.min(hi[0].ceil() as usize),
        c.h.min(hi[1].ceil() as usize),
    ]
}
fn edge(a: V, b: V, x: f64, y: f64) -> f64 {
    (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
}
fn ortho([a, b, c]: Face, x: f64, y: f64) -> Option<(f64, V)> {
    let area = edge(a, b, c[0], c[1]);
    if area == 0. {
        return None;
    }
    let weights = [
        edge(b, c, x, y) / area,
        edge(c, a, x, y) / area,
        edge(a, b, x, y) / area,
    ];
    if weights.iter().any(|v| *v < -1e-10) {
        return None;
    }
    Some((
        a[2] + weights[1] * (b[2] - a[2]) + weights[2] * (c[2] - a[2]),
        weights,
    ))
}
fn perspective(face: Face, d: V, near: f64, limit: f64) -> Option<(f64, V)> {
    // three's Ray.at with a zero origin and a unit z direction: the point's z equals t.
    let z = intersect(face, [0.; 3], d)?;
    if z < near || z >= limit {
        return None;
    }
    Some((z, weights(face, d, z)?))
}
fn weights(face: Face, d: V, z: f64) -> Option<V> {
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
    fn draw(&mut self, part: &Part, ids: [usize; 3], face: Face, key: (u32, u32)) {
        let c = self.c;
        let [x0, y0, x1, y1] = bounds(c, face);
        let y0 = y0.max(self.rows.start);
        let y1 = y1.min(self.rows.end);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let filter = if self.shadow || (c.room && part.blend == 0) {
            None
        } else {
            part.gradient(ids, face, c.step()).map(|g| g.filter(c.room))
        };
        let focal = c.h as f64 / c.span;
        let trim = c.room && projection::can_trim(&face, x1 - x0);
        for y in y0..y1 {
            let v = c.h as f64 / 2. - y as f64 - 0.5;
            let mut span = x0..x1;
            if trim {
                span = projection::span(&face, span, c.w as f64 / 2., focal, v / focal);
            }
            for x in span {
                let i = (y - self.rows.start) * c.w + x;
                let u = x as f64 + 0.5 - c.w as f64 / 2.;
                let d = [u / focal, v / focal, 1.];
                let hit = if c.room {
                    perspective(face, d, c.near, self.depth[i])
                } else {
                    ortho(face, u * c.step(), v * c.step())
                };
                let Some((z, w)) = hit else { continue };
                if !c.room
                    && (z < c.near
                        || clipped(c, part, ids, w)
                        || z > self.depth[i]
                        || (z == self.depth[i] && self.pixels[i].id != 0))
                {
                    continue;
                }
                if c.room && !self.shadow && self.defer(part, ids, key, i, z, w) {
                    continue;
                }
                let Some(rgba) = self.sample(part, ids, w, d, z, filter.as_ref()) else {
                    continue;
                };
                self.store(part, ids, face, d, i, z, w, rgba);
            }
        }
    }
    // Only translucent layers still require immediate colour sampling.
    fn defer(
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
        self.depth[i] = z;
        let pixel = &mut self.pixels[i];
        pixel.id = part.id;
        (pixel.front, pixel.code) = key;
        true
    }
    fn sample(
        &self,
        part: &Part,
        ids: [usize; 3],
        w: V,
        d: V,
        z: f64,
        filter: Option<&Filter>,
    ) -> Option<[f64; 4]> {
        if self.shadow {
            if part.cutoff >= 0. && part.alpha(ids, w) < part.cutoff {
                return None;
            }
            return Some([0., 0., 0., 1.]);
        }
        let footprint = match filter {
            None => return Some(part.colour(ids, w)),
            Some(Filter::Perspective(g)) => g.footprint(d, z),
            Some(Filter::Orthographic(f)) => *f,
        };
        Some(part.filtered(ids, w, footprint))
    }
    fn store(
        &mut self,
        part: &Part,
        ids: [usize; 3],
        face: Face,
        d: V,
        i: usize,
        z: f64,
        w: V,
        mut rgba: [f64; 4],
    ) {
        let c = self.c;
        if !self.shadow && rgba[3] < part.cutoff {
            return;
        }
        if c.room && part.blend != 0 && rgba[3] < 1. {
            if rgba[3] <= 0. {
                return;
            }
            if part.blend == 2 {
                let [a, b, c] = face;
                let n = unit(cross(sub(c, b), sub(a, b)));
                let facing = dot(n, d).abs() / dot(d, d).sqrt();
                rgba[3] *= 0.25 + 0.75 * math::pow(1. - facing.min(1.), 3.);
            }
            self.layers.push((i, z, rgba, part.id));
            return;
        }
        self.depth[i] = z;
        let p = &mut self.pixels[i];
        p.id = part.id;
        p.front = part.id;
        p.planting = part.planting();
        p.code = math::round(16777215. * (z - c.near) / (c.far - c.near)) as u32;
        if !self.shadow {
            p.rgb = from_fn(|k| rgba[k] as u8);
            p.normal = part.normal(ids, w, c.basis);
        }
    }
}
