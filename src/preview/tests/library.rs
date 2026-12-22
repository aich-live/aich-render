// Public packed-input contract, including first opaque and last glass ties.
// The fixture spans world heights -2 through 2 around the central sample.
use super::*;
use serde_json::json;

fn view(projection: &str) -> Value {
    let camera = json!({
        "position":[0,0,2], "target":[0,0,0], "up":[0,1,0], "width":3, "height":3,
        "nearM":1, "farM":4, "verticalSpanM":3, "verticalFovDeg":80, "projection":projection
    });
    json!({"camera":camera, "lightCamera":camera, "frame":{"width":3,"height":3}, "raster":"banded"})
}

fn pane(id: u8, z: f64, alpha: f64) -> Vec<u8> {
    let mut bytes = triangle();
    bytes[0] = id;
    bytes[20] = 2;
    bytes[64..72].copy_from_slice(&alpha.to_le_bytes());
    bytes[192..200].copy_from_slice(&z.to_le_bytes());
    bytes
}

#[test]
fn front_tracks_visible_glazing_and_equal_depth_order() {
    let data = view("perspective").to_string();
    let center =
        |parts: Vec<Vec<u8>>| render(&parts.concat(), data.as_bytes(), 1).unwrap().front[4];
    let mut other = triangle();
    other[0] = 7;
    assert_eq!(center(vec![triangle(), other]), 1);
    assert_eq!(center(vec![pane(2, 0.5, 0.4)]), 2);
    assert_eq!(center(vec![pane(2, 0., 0.4), triangle()]), 1);
    assert_eq!(center(vec![triangle(), pane(2, -0.5, 0.4)]), 1);
    assert_eq!(center(vec![triangle(), pane(2, 0.5, 0.)]), 1);
    assert_eq!(
        center(vec![pane(2, 0.5, 0.4), triangle(), pane(3, 0.5, 0.4)]),
        3
    );
    assert_eq!(
        center(vec![pane(2, 0.5, 0.4), triangle(), pane(3, 0.1, 0.4)]),
        2
    );
}

#[test]
fn cut_excludes_the_plane_and_everything_above_it() {
    for raster in ["serial", "banded"] {
        let mut data = view("orthographic");
        data["raster"] = json!(raster);
        let mut at = |y: f64| {
            data["cutY"] = json!(y);
            render(&triangle(), data.to_string().as_bytes(), 1)
                .unwrap()
                .front
        };
        assert_eq!(at(-2.), vec![0; 9]);
        assert_eq!(at(0.), vec![0, 0, 0, 0, 0, 0, 1, 1, 1]);
        assert_eq!(at(3.), vec![0, 1, 0, 1, 1, 1, 1, 1, 1]);
    }
}

#[test]
fn malformed_inputs_and_room_cuts_return_errors() {
    let mut data = view("perspective");
    let bytes = data.to_string();
    assert!(render(&triangle(), bytes.as_bytes(), 0).is_err());
    assert!(render(&triangle()[..300], bytes.as_bytes(), 1).is_err());
    assert!(render(&triangle(), b"{", 1).is_err());
    let mut bad = triangle();
    bad[296..300].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(render(&bad, bytes.as_bytes(), 1).is_err());
    data["cutY"] = json!(0);
    assert!(render(&triangle(), data.to_string().as_bytes(), 1).is_err());
    data = view("orthographic");
    data["cutY"] = json!("0");
    assert!(render(&triangle(), data.to_string().as_bytes(), 1).is_err());
    data["cutY"] = json!(1);
    data["frame"]["width"] = json!(4294967299_u64);
    assert!(render(&triangle(), data.to_string().as_bytes(), 1).is_err());
}
