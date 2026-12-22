// Synthetic orthographic and perspective fixtures exercise the packed mesh boundary.
// No reference images or exported template assets are needed for these checks.
use super::*;

fn triangle() -> Vec<u8> {
    let mut data = Vec::new();
    for v in [1u32, 3, 3, 0, 0, 0, 0, 0, 0, 0] {
        data.extend(v.to_le_bytes());
    }
    for v in [1_f64, 0., 0., 1., -1.] {
        data.extend(v.to_le_bytes());
    }
    for n in [16, 11] {
        for i in 0..n {
            data.extend((if i % 5 == 0 { 1_f64 } else { 0. }).to_le_bytes());
        }
    }
    for v in [
        -2_f32, -2., 0., 2., -2., 0., 0., 2., 0., 0., 0., 1., 0., 0., 1., 0., 0., 1.,
    ] {
        data.extend(v.to_le_bytes());
    }
    for v in [0u32, 1, 2] {
        data.extend(v.to_le_bytes());
    }
    data
}

#[test]
fn both_projections_preserve_the_front_surface() {
    let parts = mesh::read(&triangle()).unwrap();
    for projection in ["orthographic", "perspective"] {
        let c = Camera::read(&serde_json::json!({
        "position":[0,0,2],"target":[0,0,0],"up":[0,1,0],"width":3,"height":3,
        "nearM":1,"farM":3,"verticalSpanM":3,"verticalFovDeg":80,"projection":projection
        }))
        .unwrap();
        let pixels = raster::render(&parts, &c, false);
        let p = pixels[4];
        assert_eq!(p.code, 8388608);
        assert_eq!(p.normal, [128, 128, 255]);
        assert_eq!(p.rgb, [255, 0, 0]);
        if c.room {
            let single = sky::sample(&tree::Tree::new(&parts), &c, &pixels, 1);
            assert!(single[4] > 0.);
            assert_eq!(
                single,
                sky::sample(&tree::Tree::new(&parts), &c, &pixels, 3)
            );
        }
    }
}

#[test]
fn malformed_attributes_fail() {
    let mut data = triangle();
    data.pop();
    assert!(mesh::read(&data).is_err());
}

#[test]
fn transfer_round_trip() {
    for b in 0..=255 {
        assert_eq!(mesh::srgb(mesh::linear(b)), b as f64);
    }
    assert_eq!(math::round(-2.5), -2.);
    assert_eq!(math::pow(0.5, 3.), 0.125);
    assert_eq!(math::exp(-1.), 0.36787944117144233);
}

#[test]
fn preview_png_preserves_identity_and_rgba() {
    let pixels = [[1, 127, 255, 0], [0, 255, 128, 255]];
    let bytes = image::encode(1, 2, "fixture", &pixels).unwrap();
    let mut reader = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
    let mut decoded = [0; 8];
    let frame = reader.next_frame(&mut decoded).unwrap();
    assert_eq!((frame.width, frame.height), (1, 2));
    assert_eq!(frame.color_type, png::ColorType::Rgba);
    assert_eq!(decoded.as_slice(), pixels.as_flattened());
    let text = &reader.info().uncompressed_latin1_text;
    assert_eq!(text.len(), 1);
    assert_eq!(text[0].keyword, "Aich reference");
    assert_eq!(text[0].text, "fixture");
}

fn timed<T>(name: &str, stage: impl FnOnce() -> T) -> T {
    let start = std::time::Instant::now();
    let result = stage();
    println!("{name} {} ms", start.elapsed().as_secs_f64() * 1000.);
    result
}

fn digest<const N: usize>(name: &str, rows: impl Iterator<Item = [u8; N]>) {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for bytes in rows {
        hash.update(bytes);
    }
    println!("{name} {:x}", hash.finalize());
}

// Compare with profile-p1.ts on the same template. Run in release mode with --nocapture.
#[test]
#[ignore = "requires P1_ROOM pointing at an exported template room.json"]
fn profile_room() -> Result<()> {
    let file = std::env::var("P1_ROOM")?;
    let data: Value = serde_json::from_slice(&input(&file)?)?;
    let view = Camera::read(&data["camera"])?;
    assert!(view.room);
    let light = Camera::read(&data["lightCamera"])?;
    let path = Path::new(&file).with_file_name("parts.bin");
    let parts = timed("load", || mesh::read(&input(path.to_str().unwrap())?))?;
    let pixels = timed("mesh", || raster::render(&parts, &view, false));
    if let Some(path) = std::env::var_os("P1_HITS") {
        compare_hits(Path::new(&path), &view, &parts, &pixels)?;
    }
    let _shadow = timed("shadow", || raster::render(&parts, &light, true));
    let sky = timed("sky", || {
        sky::sample(&tree::Tree::new(&parts), &view, &pixels, 3)
    });
    let contact = timed("contact", || {
        let depth = shade::depths(&view, &pixels);
        let mut values = vec![1_f32; pixels.len()];
        parallel(&mut values, 3, |i| {
            if pixels[i].id == 0 {
                return 1.;
            }
            shade::contact(&view, &pixels, &depth, i) as f32
        });
        values
    });
    digest_mesh(&pixels);
    digest("sky", sky.into_iter().map(f32::to_le_bytes));
    digest("contact", contact.into_iter().map(f32::to_le_bytes));
    Ok(())
}

fn digest_mesh(pixels: &[Pixel]) {
    let alpha = |p: &Pixel| if p.id == 0 { 0 } else { 255 };
    digest("hits", pixels.iter().map(|p| (p.id as u16).to_le_bytes()));
    digest(
        "depth",
        pixels.iter().map(|p| {
            let [_, r, g, b] = p.code.to_be_bytes();
            [r, g, b, alpha(p)]
        }),
    );
    for (name, normal) in [("normal", true), ("colour", false)] {
        digest(
            name,
            pixels.iter().map(|p| {
                let [r, g, b] = if normal { p.normal } else { p.rgb };
                [r, g, b, alpha(p)]
            }),
        );
    }
    digest(
        "glass",
        pixels.iter().flat_map(|p| p.glass).map(f32::to_le_bytes),
    );
}

#[test]
fn room_orders_hits_before_depth_encoding() {
    let camera = Camera::read(&serde_json::json!({
        "position":[0,0,2],"target":[0,0,0],"up":[0,1,0],"width":3,"height":3,
        "nearM":1,"farM":4,"verticalFovDeg":80,"projection":"perspective"
    }))
    .unwrap();
    let mut parts = mesh::read(&[triangle(), triangle()].concat()).unwrap();
    parts[1].id = 2;
    let center = |parts: &[Part]| raster::render(parts, &camera, false)[4];
    let first = center(&parts);
    assert_eq!(first.id, 1);
    for point in &mut parts[1].points {
        point[2] = 1e-9;
    }
    let closer = center(&parts);
    assert_eq!(closer.id, 2);
    assert_eq!(closer.code, first.code);
    parts.reverse();
    assert_eq!(center(&parts).id, 2);
}

#[test]
fn sky_visits_nearest_valid_triangle_from_either_side() {
    let mut parts = mesh::read(&triangle().repeat(12)).unwrap();
    for (i, part) in parts.iter_mut().enumerate() {
        for point in &mut part.points {
            point[2] = i as f64;
        }
    }
    let tree = tree::Tree::new(&parts);
    for sign in [-1., 1.] {
        let d = [0., 0., sign];
        assert_eq!(tree.hit([0., 0., 5.], d), 1.);
        assert_eq!(tree.hit([0., 0., 5.5], d), 0.5);
        assert_eq!(tree.hit([3., 0., 5.], d), f64::INFINITY);
    }
}

fn compare_hits(path: &Path, c: &Camera, parts: &[Part], pixels: &[Pixel]) -> Result<()> {
    let bytes = std::fs::read(path)?;
    assert_eq!(bytes.len(), pixels.len() * 2);
    for (i, pair) in bytes.chunks_exact(2).enumerate() {
        let expected = u16::from_le_bytes(pair.try_into()?) as u32;
        if expected == pixels[i].id {
            continue;
        }
        let (x, y) = c.xy(i);
        let focal = c.h as f64 / c.span;
        let d = [x / focal, y / focal, 1.];
        println!("pixel {i} direction {d:?} basis {:?}", c.basis);
        for part in parts {
            for (face, ids) in part.faces.iter().enumerate() {
                let points = ids.map(|j| project(sub(part.points[j], c.eye), c.basis));
                if let Some(z) = raster::intersect(points, [0.; 3], d) {
                    if z >= c.near && z < c.far {
                        println!(
                            "entity {} face {face} blend {} depth {z:.17}",
                            part.id, part.blend
                        );
                    }
                }
            }
        }
        return Err(format!("pixel {i} expected {expected}, got {}", pixels[i].id).into());
    }
    Ok(())
}

#[test]
fn shared_texture_preserves_wrapping_and_rejects_bad_references() {
    let mut first = triangle();
    first[12] = 1;
    first[24] = 2;
    first[28] = 1;
    for _ in 0..3 {
        first.extend((-0.25_f32).to_le_bytes());
        first.extend(0_f32.to_le_bytes());
    }
    let mut second = first.clone();
    second[12] = 2;
    second.extend(0_u32.to_le_bytes());
    assert!(mesh::read(&second).is_err());
    first.extend([0, 0, 0, 255, 255, 0, 0, 255]);
    first.extend_from_slice(&second);
    let parts = mesh::read(&first).unwrap();
    assert_eq!(parts.len(), 2);
    for part in parts {
        let pixel = part.colour([0, 1, 2], [1., 0., 0.]);
        assert_eq!(pixel, [255., 0., 0., 1.]);
    }
    second[24] = 1;
    first.truncate(first.len() - second.len());
    first.extend(second);
    assert!(mesh::read(&first).is_err());
}

#[test]
fn only_tagged_finishes_average_minified_checks_in_linear_light() {
    let mut data = triangle();
    data[24] = 2;
    data[28] = 2;
    for v in [-7.75_f32, -7.75, 8.25, -7.75, 0.25, 8.25] {
        data.extend(v.to_le_bytes());
    }
    let mut shared = data.clone();
    shared[12] = 4;
    shared.extend(0u32.to_le_bytes());
    for b in [0u8, 255, 255, 0] {
        data.extend([b, b, b, 255]);
    }
    for projection in ["orthographic", "perspective"] {
        let c = Camera::read(&serde_json::json!({
            "position":[0,0,2],"target":[0,0,0],"up":[0,1,0],"width":3,"height":3,
            "nearM":1,"farM":3,"verticalSpanM":3,"verticalFovDeg":80,"projection":projection
        }))
        .unwrap();
        data[12] = 1;
        let plain = mesh::read(&data).unwrap();
        assert_eq!(raster::render(&plain, &c, false)[4].rgb, [0; 3]);
        data[12] = 3;
        let parts = mesh::read(&[data.clone(), shared.clone()].concat()).unwrap();
        for part in parts.chunks(1) {
            assert_eq!(raster::render(part, &c, false)[4].rgb, [188, 0, 0]);
        }
    }
}

mod foliage;
mod library;
