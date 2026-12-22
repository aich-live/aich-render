// Nearest double-sided sky intersection with a one-millimetre near plane.
// Only opaque world-space geometry enters the Float32 probe mesh.
use super::*;
type Face = [V; 3];
pub struct Tree {
    faces: Vec<Face>,
    nodes: Vec<Node>,
    root: Child,
}
mod build;
mod slabs;
#[cfg(test)]
mod tests;
use build::{bounds, split};
use slabs::Ray;

// A zero count denotes a branch. Face indices fit in u32 under the packed input limit.
#[derive(Clone, Copy, Default)]
struct Child {
    index: u32,
    count: u32,
}
#[derive(Default)]
struct Node {
    planes: [[[f32; 4]; 2]; 3],
    children: [Child; 4],
    mask: u32,
}

impl Tree {
    pub fn new(parts: &[Part]) -> Self {
        let count = parts
            .iter()
            .filter(|p| p.blend == 0)
            .map(|p| p.faces.len())
            .sum();
        let mut faces = Vec::with_capacity(count);
        for p in parts.iter().filter(|p| p.blend == 0) {
            for ids in &p.faces {
                faces.push(ids.map(|i| p.points[i].map(|x| x as f32 as f64)));
            }
        }
        Self::from_faces(faces)
    }

    fn from_faces(faces: Vec<Face>) -> Self {
        let mut tree = Self {
            faces,
            nodes: vec![],
            root: Child::default(),
        };
        if !tree.faces.is_empty() {
            let mut root = Node::default();
            tree.build(0, tree.faces.len(), &mut root, 0, false);
            tree.root = root.children[0];
        }
        tree
    }

    // At odd levels splice the two grandchildren directly into the parent's free lanes.
    fn build(&mut self, start: usize, end: usize, parent: &mut Node, lane: usize, splice: bool) {
        let faces = &mut self.faces[start..end];
        let (lo, hi) = bounds(faces);
        let mid = split(faces, lo, hi).map(|n| start + n);
        if let (true, Some(m)) = (splice, mid) {
            self.build(start, m, parent, lane, false);
            self.build(m, end, parent, lane + 1, false);
            return;
        }
        let child = if let Some(m) = mid {
            let index = self.nodes.len() as u32;
            self.nodes.push(Node::default());
            let mut node = Node::default();
            self.build(start, m, &mut node, 0, true);
            self.build(m, end, &mut node, 2, true);
            self.nodes[index as usize] = node;
            Child { index, count: 0 }
        } else {
            Child {
                index: start as u32,
                count: (end - start) as u32,
            }
        };
        parent.children[lane] = child;
        parent.mask |= 1 << lane;
        for i in 0..3 {
            parent.planes[i][0][lane] = lo[i] as f32;
            parent.planes[i][1][lane] = hi[i] as f32;
        }
    }

    #[cfg(test)]
    pub fn hit(&self, p: V, d: V) -> f64 {
        self.trace(p, &Direction::new(d), &mut Stack::default())
    }

    pub fn trace(&self, p: V, dir: &Direction, stack: &mut Stack) -> f64 {
        if self.faces.is_empty() {
            return f64::INFINITY;
        }
        let ray = Ray { p, dir };
        #[cfg(target_arch = "x86_64")]
        if dir.avx {
            // Direction construction checked AVX availability and finite reciprocals.
            return unsafe { self.avx_trace(&ray, stack) };
        }
        #[cfg(target_feature = "simd128")]
        if dir.finite {
            return self.walk(&ray, stack, Ray::simd128);
        }
        self.walk(&ray, stack, Ray::scalar)
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx")]
    unsafe fn avx_trace(&self, ray: &Ray, stack: &mut Stack) -> f64 {
        self.walk(ray, stack, |r, n, best| unsafe { r.avx(n, best) })
    }

    #[inline(always)]
    fn walk<'a, N: Into<[f64; 4]>>(
        &self,
        ray: &Ray<'a>,
        stack: &mut Stack,
        entries: impl Fn(&Ray<'a>, &Node, f64) -> (u32, N),
    ) -> f64 {
        let mut best = f64::INFINITY;
        let mut child = self.root;
        loop {
            if child.count == 0 {
                let node = &self.nodes[child.index as usize];
                let (mask, near) = entries(ray, node, best);
                let hits = mask & node.mask;
                if hits != 0 {
                    child = if hits.is_power_of_two() {
                        node.children[hits.trailing_zeros() as usize]
                    } else {
                        stack.defer(node, hits, near.into())
                    };
                    continue;
                }
            } else {
                let start = child.index as usize;
                for &face in &self.faces[start..start + child.count as usize] {
                    if let Some(t) = ray.dir.projection.intersect(face, ray.p) {
                        let v = sub(add(ray.p, mul(ray.dir.d, t)), ray.p);
                        let distance = dot(v, v).sqrt();
                        if distance >= 0.001 {
                            best = best.min(distance);
                        }
                    }
                }
            }
            loop {
                let Some((entry, next)) = stack.0.pop() else {
                    return best;
                };
                if entry <= best {
                    child = next;
                    break;
                }
            }
        }
    }
}

#[derive(Default)]
pub struct Stack(Vec<(f64, Child)>);

impl Stack {
    // Descend immediately into the nearest box. Recheck deferred entries
    // against the improved distance when popping them.
    #[inline(always)]
    fn defer(&mut self, node: &Node, mut hits: u32, near: [f64; 4]) -> Child {
        let mut first = hits.trailing_zeros() as usize;
        hits &= hits - 1;
        while hits != 0 {
            let mut other = hits.trailing_zeros() as usize;
            hits &= hits - 1;
            if near[other] < near[first] {
                std::mem::swap(&mut first, &mut other);
            }
            self.0.push((near[other], node.children[other]));
        }
        node.children[first]
    }
}

pub struct Direction {
    pub d: V,
    inv: V,
    #[cfg(any(target_arch = "x86_64", target_feature = "simd128"))]
    sign: [usize; 3],
    projection: raster::Projection,
    #[cfg(target_arch = "x86_64")]
    avx: bool,
    #[cfg(target_feature = "simd128")]
    finite: bool,
}

impl Direction {
    pub fn new(d: V) -> Self {
        let inv = d.map(|x| 1. / x);
        Self {
            d,
            inv,
            #[cfg(any(target_arch = "x86_64", target_feature = "simd128"))]
            sign: d.map(|x| (x < 0.) as usize),
            projection: raster::Projection::new(d),
            #[cfg(target_arch = "x86_64")]
            avx: is_x86_feature_detected!("avx") && inv.into_iter().all(f64::is_finite),
            #[cfg(target_feature = "simd128")]
            finite: inv.into_iter().all(f64::is_finite),
        }
    }
}
