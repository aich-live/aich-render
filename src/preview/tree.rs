// Nearest double-sided sky intersection with a one-millimetre near plane.
// Only opaque world-space geometry enters the Float32 probe mesh.
use super::*;
type Face = [[f32; 3]; 3];
pub struct Tree {
    leaves: Vec<Block>,
    nodes: Vec<Node>,
    root: Child,
}
mod build;
mod leaf;
mod slabs;
#[cfg(test)]
mod tests;
use build::{split, Extent, Item};
use leaf::Block;
pub use slabs::Origin;

// A zero count denotes a branch. Block indices fit in u32 under the packed input limit.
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
                faces.push(ids.map(|i| p.points[i].map(|x| x as f32)));
            }
        }
        Self::from_faces(&faces)
    }

    fn from_faces(faces: &[Face]) -> Self {
        let mut tree = Self {
            leaves: vec![],
            nodes: vec![],
            root: Child::default(),
        };
        if !faces.is_empty() {
            let mut items: Vec<_> = faces
                .iter()
                .enumerate()
                .map(|(i, f)| Item::new(i, f))
                .collect();
            let mut root = Node::default();
            tree.build(faces, &mut items, &mut root, 0, false);
            tree.root = root.children[0];
        }
        tree
    }

    // At odd levels splice the two grandchildren directly into the parent's free lanes.
    fn build(
        &mut self,
        faces: &[Face],
        items: &mut [Item],
        parent: &mut Node,
        lane: usize,
        splice: bool,
    ) {
        let mut extent = Extent::EMPTY;
        for item in items.iter() {
            extent.merge(&item.extent);
        }
        let mid = split(items, &extent);
        if let (true, Some(m)) = (splice, mid) {
            let (left, right) = items.split_at_mut(m);
            self.build(faces, left, parent, lane, false);
            self.build(faces, right, parent, lane + 1, false);
            return;
        }
        let child = if let Some(m) = mid {
            let index = self.nodes.len() as u32;
            self.nodes.push(Node::default());
            let mut node = Node::default();
            let (left, right) = items.split_at_mut(m);
            self.build(faces, left, &mut node, 0, true);
            self.build(faces, right, &mut node, 2, true);
            self.nodes[index as usize] = node;
            Child { index, count: 0 }
        } else {
            let index = self.leaves.len() as u32;
            self.leaves
                .extend(items.chunks(4).map(|group| Block::new(faces, group)));
            Child {
                index,
                count: self.leaves.len() as u32 - index,
            }
        };
        parent.children[lane] = child;
        parent.mask |= 1 << lane;
        for i in 0..3 {
            parent.planes[i][0][lane] = extent.lo[i];
            parent.planes[i][1][lane] = extent.hi[i];
        }
    }

    #[cfg(test)]
    pub fn hit(&self, p: V, d: V) -> f64 {
        self.trace(&Origin::new(p), &Direction::new(d), &mut Stack::default())
    }

    // The box test only skips faces beyond the best hit, so the distance depends neither on the
    // order of the visits nor on the faces tried first.
    pub fn trace(&self, origin: &Origin, dir: &Direction, stack: &mut Stack) -> f64 {
        let Some(block) = self.leaves.get(stack.last) else {
            return f64::INFINITY;
        };
        let mut best = block.nearest(origin.p, dir, f64::INFINITY);
        let mut limit = slabs::reach(best);
        let mut child = self.root;
        loop {
            if child.count == 0 {
                let node = &self.nodes[child.index as usize];
                let (mask, near) = slabs::entries(node, origin, dir, limit);
                let hits = mask & node.mask;
                if hits != 0 {
                    child = stack.defer(node, hits, near);
                    continue;
                }
            } else {
                let start = child.index as usize;
                let blocks = &self.leaves[start..start + child.count as usize];
                for (i, block) in blocks.iter().enumerate() {
                    let distance = block.nearest(origin.p, dir, best);
                    if distance < best {
                        best = distance;
                        stack.last = start + i;
                    }
                }
                limit = slabs::reach(best);
            }
            loop {
                let Some((entry, next)) = stack.boxes.pop() else {
                    return best;
                };
                if entry <= limit {
                    child = next;
                    break;
                }
            }
        }
    }
}

// Deferred boxes, and the block of the last hit. The next ray often hits it again.
#[derive(Default)]
pub struct Stack {
    boxes: Vec<(f32, Child)>,
    last: usize,
}

impl Stack {
    // Descend immediately into the nearest box. Recheck deferred entries
    // against the improved distance when popping them.
    #[inline(always)]
    fn defer(&mut self, node: &Node, mut hits: u32, near: [f32; 4]) -> Child {
        let mut first = hits.trailing_zeros() as usize;
        hits &= hits - 1;
        while hits != 0 {
            let mut other = hits.trailing_zeros() as usize;
            hits &= hits - 1;
            if near[other & 3] < near[first & 3] {
                std::mem::swap(&mut first, &mut other);
            }
            self.boxes.push((near[other & 3], node.children[other & 3]));
        }
        node.children[first & 3]
    }
}

pub struct Direction {
    pub d: V,
    // A ray in the plane of a slab never leaves it within reach of a finite reciprocal.
    inv: [f32; 3],
    sign: [usize; 3],
    projection: raster::Projection,
}

impl Direction {
    pub fn new(d: V) -> Self {
        let inv = d.map(|x| (1. / x).clamp(-1e30, 1e30) as f32);
        Self {
            d,
            inv,
            // Negative zero has a negative reciprocal.
            sign: inv.map(|x| (x < 0.) as usize),
            projection: raster::Projection::new(d),
        }
    }
}
