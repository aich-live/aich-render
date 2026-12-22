// Compare the banded raster's winning hits and cutout shadows against the serial raster,
// including odd row counts.
use super::*;

fn camera(projection: &str) -> Camera {
    Camera::read(&serde_json::json!({
        "position":[0,0,2],"target":[0,0,0],"up":[0,1,0],"width":3,"height":3,
        "nearM":1,"farM":3,"verticalSpanM":3,"verticalFovDeg":80,"projection":projection
    }))
    .unwrap()
}

fn card(alpha: u8) -> Vec<u8> {
    let mut data = triangle();
    for offset in [12, 16, 24, 28] {
        data[offset] = 1;
    }
    data[72..80].copy_from_slice(&0.5_f64.to_le_bytes());
    data.extend([0; 24]);
    for _ in 0..12 {
        data.extend(1_f32.to_le_bytes());
    }
    data.extend([255, 255, 255, alpha]);
    data
}

#[test]
fn room_finish_uses_material_alpha_even_with_a_transparent_texel() {
    let mut finish = card(0);
    finish[12] = 3;
    let mut parts = mesh::read(&[finish, triangle()].concat()).unwrap();
    parts[0].id = 17;
    let pixels = raster::render(&parts, &camera("perspective"), false);
    assert_eq!((pixels[4].id, pixels[4].front), (17, 17));
    assert_eq!(pixels[4].code, 8388608);
}

#[test]
fn cutout_and_depth_ties_match_in_both_passes() {
    let light = camera("orthographic");
    for projection in ["perspective", "orthographic"] {
        let view = camera(projection);
        for alpha in [0, 255] {
            let mut parts = mesh::read(&[card(alpha), triangle()].concat()).unwrap();
            parts[1].id = 2;
            let (pixels, shadow) = raster::passes(&parts, &view, &light, 1, false);
            assert_eq!(pixels[4].id, if alpha == 0 { 2 } else { 1 });
            assert_eq!(pixels[4].planting, alpha != 0);
            assert_eq!(shadow[4].id, pixels[4].id);
            for threads in [1, 3] {
                let (fast, map) = raster::passes(&parts, &view, &light, threads, true);
                for (a, b) in fast.iter().zip(&pixels) {
                    assert_eq!(
                        (a.id, a.code, a.rgb, a.normal),
                        (b.id, b.code, b.rgb, b.normal)
                    );
                    assert_eq!(a.planting, b.planting);
                    assert_eq!((a.front, a.glass), (b.front, b.glass));
                }
                for (a, b) in map.iter().zip(&shadow) {
                    assert_eq!((a.id, a.code), (b.id, b.code));
                }
            }
        }
    }
}
