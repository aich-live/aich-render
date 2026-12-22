// Partition only by output row, preserving primitive and transparent-layer
// order within each pixel. Keep the shadow pass independent of the view.
use super::*;

pub fn passes(
    parts: &[Part],
    view: &Camera,
    light: &Camera,
    threads: usize,
    fast: bool,
) -> (Vec<Pixel>, Vec<Pixel>) {
    let draw = |camera: &Camera, shadow: bool| {
        if fast && !camera.room {
            deferred::render(parts, camera, shadow, !shadow && threads >= 3)
        } else {
            render(parts, camera, shadow)
        }
    };
    if view.cut.is_some() {
        return (draw(view, false), Vec::new());
    }
    if fast && view.room && threads >= 3 {
        // The tree uses one worker. Share the other two between the room and light.
        let mid = view.h / 2;
        return std::thread::scope(|scope| {
            let bottom = scope.spawn(|| render_rows(parts, view, false, mid..view.h));
            let shadow = draw(light, true);
            let mut top = render_rows(parts, view, false, 0..mid);
            top.extend(bottom.join().unwrap());
            (top, shadow)
        });
    }
    if threads == 1 {
        return (draw(view, false), draw(light, true));
    }
    std::thread::scope(|scope| {
        let shadow = scope.spawn(|| draw(light, true));
        (draw(view, false), shadow.join().unwrap())
    })
}

// A convex band boundary excludes the whole part if every projected vertex
// lies beyond it. Leave near-plane crossings to the original polygon clipper.
pub(super) fn outside(c: &Camera, points: &[V], first: usize, end: usize) -> bool {
    let focal = c.h as f64 / c.span;
    let screen = |p: &V| {
        let offset = if c.room {
            focal * p[1] / p[2]
        } else {
            p[1] / c.step()
        };
        c.h as f64 / 2. - offset
    };
    let visible = |p: &V| !c.room || p[2] >= c.near;
    (first > 0
        && points
            .iter()
            .all(|p| visible(p) && screen(p) <= first as f64))
        || (end < c.h && points.iter().all(|p| visible(p) && screen(p) >= end as f64))
}
