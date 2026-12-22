// Packed planes with four texels per metre and two-texel black and white stripes.
// Shift the pattern instead of the ray to keep the same central footprint.
use super::*;

fn stripes(floor: bool, phase: f32) -> Vec<Part> {
    let mut data = triangle();
    data[12] = 3;
    data[24] = 8;
    data[28] = 8;
    let points = [(-4_f32, -2_f32), (4., -2.), (0., 4.)];
    for (i, (x, y)) in points.into_iter().enumerate() {
        let p = if floor {
            [x, -0.875, -4. - y]
        } else {
            [x, y, -4.]
        };
        for (j, coordinate) in p.into_iter().enumerate() {
            let at = 296 + 12 * i + 4 * j;
            data[at..at + 4].copy_from_slice(&coordinate.to_le_bytes());
        }
        data.extend(((4. * x + phase) / 8.).to_le_bytes());
        data.extend((y / 2.).to_le_bytes());
    }
    for i in 0..64 {
        let b = if i % 4 < 2 { 0 } else { 255 };
        data.extend([b, b, b, 255]);
    }
    mesh::read(&data).unwrap()
}

#[test]
fn grazing_floor_preserves_near_stripe_contrast() {
    let camera = Camera::read(&serde_json::json!({
        "position":[0,0,0],"target":[0,0,-1],"up":[0,1,0],"width":3,"height":32,
        "nearM":1,"farM":10,"verticalFovDeg":90,"projection":"perspective"
    }))
    .unwrap();
    // Row 19 hits at depth 0.875 * 16 / 3.5 = 4. One pixel spans one
    // texel across the stripes and 32/7 along them. Integrate white [2,4].
    for center in [1_f32, 1.75, 2., 2.25, 3.] {
        let left = (center - 0.5).max(2.);
        let right = (center + 0.5).min(4.);
        let expected = mesh::srgb((right - left).max(0.) as f64) as u8;
        let pixels = raster::render(&stripes(true, center), &camera, false);
        assert_eq!(pixels[19 * 3 + 1].rgb, [expected, 0, 0], "phase {center}");
    }
}

#[test]
fn face_on_plane_matches_trilinear_at_half_level() {
    let camera = Camera::read(&serde_json::json!({
        "position":[0,0,0],"target":[0,0,-1],"up":[0,1,0],"width":1,"height":1,
        "nearM":1,"farM":10,"verticalSpanM":std::f64::consts::SQRT_2 / 4.,
        "projection":"orthographic"
    }))
    .unwrap();
    // At u = 0.5 texels the base is black and mip one wraps 25% white.
    // Equal axes of sqrt(2) texels mix the two levels equally.
    let pixels = raster::render(&stripes(false, 0.5), &camera, false);
    assert_eq!(pixels[0].rgb, [mesh::srgb(0.125) as u8, 0, 0]);
}
