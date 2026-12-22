// Check both dispatch and scalar traversal against an unpruned face scan.
// Layered squares put shared edges on box boundaries and behind the near limit.
use super::*;

fn brute(faces: &[Face], p: V, d: V) -> f64 {
    let mut best = f64::INFINITY;
    for &face in faces {
        if let Some(t) = raster::intersect(face, p, d) {
            let delta = sub(add(p, mul(d, t)), p);
            let distance = dot(delta, delta).sqrt();
            if distance >= 0.001 {
                best = best.min(distance);
            }
        }
    }
    best
}

#[test]
fn nearest_matches_all_faces() {
    let mut faces = Vec::new();
    for z in -8..=8 {
        let z = z as f64;
        let a = [-1., -1., z];
        let b = [1., -1., z];
        let c = [1., 1., z];
        let d = [-1., 1., z];
        faces.extend([[a, b, c], [a, c, d]]);
    }
    let tree = Tree::from_faces(faces);
    assert!(tree.nodes.len() > 1);
    let mut stack = Stack::default();
    for p in [
        [0., 0., -0.001],
        [0., 0., -0.0005],
        [1., 1., 3.5],
        [-1., 0., 0.],
        [2., 2., 9.],
    ] {
        for x in -2..=2 {
            for y in -2..=2 {
                for z in [-1., -0., 1.] {
                    if x == 0 && y == 0 && z == 0. {
                        continue;
                    }
                    let d = unit([x as f64, y as f64, z]);
                    let dir = Direction::new(d);
                    let expected = brute(&tree.faces, p, d).to_bits();
                    let ray = Ray { p, dir: &dir };
                    let scalar = tree.walk(&ray, &mut stack, Ray::scalar);
                    assert_eq!(scalar.to_bits(), expected, "scalar {p:?} {d:?}");
                    assert_eq!(tree.hit(p, d).to_bits(), expected, "dispatch {p:?} {d:?}");
                }
            }
        }
    }
}

#[test]
fn random_float32_scenes_match_unpruned_distances() {
    let mut seed = 0xb72c_415d_u32;
    let mut point = || {
        from_fn(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed as i32 as f32 / 268435456.) as f64
        })
    };
    for count in [1, 4, 5, 17, 63, 256] {
        let mut faces = Vec::new();
        for i in 0..count {
            let [a, b, c] = [point(), point(), point()];
            faces.push(match i % 8 {
                0 => [a; 3],
                1 => [a, b, a],
                2 => [a, [a[0], b[1], a[2]], [a[0], c[1], a[2]]],
                _ => [a, b, c],
            });
        }
        let tree = Tree::from_faces(faces);
        let mut stack = Stack::default();
        for i in 0..1024 {
            let p = point();
            let mut d = point();
            if i % 4 == 0 {
                d[i % 3] = -0.;
            }
            let d = unit(d);
            let expected = brute(&tree.faces, p, d).to_bits();
            let dir = Direction::new(d);
            let actual = tree.trace(p, &dir, &mut stack);
            assert_eq!(actual.to_bits(), expected, "{count} faces {p:?} {d:?}");
            assert!(stack.0.is_empty());
        }
    }
}
