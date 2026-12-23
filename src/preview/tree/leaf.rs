// Four faces side by side for the watertight test of raster::Projection. Every lane does the
// same Float64 operations in the same order, so its ray parameter has the same bits.
use super::{build::Item, *};
use lanes::{below2, max2, min2, mul2, splat2, store2, sub2, widen2, Double};

// Coordinates by axis, vertex and pair of lanes. Spare lanes repeat the last face.
pub(super) struct Block([[[[f32; 2]; 2]; 3]; 3]);

struct Sheared {
    x: Double,
    y: Double,
    z: Double,
}

impl Block {
    pub fn new(faces: &[Face], items: &[Item]) -> Self {
        let face = |i: usize| &faces[items[i.min(items.len() - 1)].face as usize];
        Self(from_fn(|axis| {
            from_fn(|vertex| from_fn(|pair| from_fn(|i| face(2 * pair + i)[vertex][axis])))
        }))
    }

    // The smaller of `best` and the distance to the nearest face at least a millimetre away.
    #[inline(always)]
    pub fn nearest(&self, p: V, dir: &Direction, mut best: f64) -> f64 {
        for pair in 0..2 {
            let shear = self.shear(p, dir, pair);
            let [a, b, c] = [shear(0), shear(1), shear(2)];
            let cross = |p: &Sheared, q: &Sheared| sub2(mul2(p.x, q.y), mul2(p.y, q.x));
            let (u, v, w) = (cross(&c, &b), cross(&a, &c), cross(&b, &a));
            let zero = splat2(0.);
            let negative = below2(min2(u, min2(v, w)), zero);
            let positive = below2(zero, max2(u, max2(v, w)));
            let hits = !(negative & positive) & 3;
            if hits == 0 {
                continue;
            }
            let edges = [u, v, w].map(store2);
            let depths = [a.z, b.z, c.z].map(store2);
            for lane in 0..2 {
                if hits & 1 << lane == 0 {
                    continue;
                }
                let of = |values: &[[f64; 2]; 3]| values.map(|v| v[lane]);
                if let Some(t) = dir.projection.parameter(of(&edges), of(&depths)) {
                    let v = sub(add(p, mul(dir.d, t)), p);
                    let distance = dot(v, v).sqrt();
                    if distance >= 0.001 {
                        best = best.min(distance);
                    }
                }
            }
        }
        best
    }

    #[inline(always)]
    fn shear(&self, p: V, dir: &Direction, pair: usize) -> impl Fn(usize) -> Sheared + '_ {
        let (axes, [sx, sy, _]) = dir.projection.parts();
        let [zs, xs, ys] = axes.map(|k| &self.0[k]);
        let [oz, ox, oy] = axes.map(|k| splat2(p[k]));
        let (sx, sy) = (splat2(sx), splat2(sy));
        move |vertex| {
            let z = sub2(widen2(&zs[vertex][pair]), oz);
            let x = sub2(sub2(widen2(&xs[vertex][pair]), ox), mul2(sx, z));
            let y = sub2(sub2(widen2(&ys[vertex][pair]), oy), mul2(sy, z));
            Sheared { x, y, z }
        }
    }
}
