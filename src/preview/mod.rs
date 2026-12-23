// Render packed triangle records with a JSON view.
// Keep all scene arithmetic in doubles until an explicit raster storage boundary.
mod finish;
mod lanes;
// The constants keep every digit of the fdlibm sources.
#[allow(clippy::approx_constant, clippy::excessive_precision)]
mod math;
mod mesh;
mod raster;
mod shade;
mod sky;
mod smooth;
mod tree;
use crate::{
    vector::{cross, dot, sub, V},
    Result,
};
use mesh::Part;
use raster::Pixel;
use serde_json::Value;
use std::array::from_fn;

fn add(a: V, b: V) -> V {
    from_fn(|i| a[i] + b[i])
}
fn mul(a: V, k: f64) -> V {
    a.map(|x| x * k)
}
fn unit(a: V) -> V {
    mul(a, 1. / dot(a, a).sqrt())
}
fn hypot(a: V) -> f64 {
    let m = a.into_iter().map(f64::abs).fold(0., f64::max);
    if m == 0. {
        return 0.;
    }
    let mut sum = 0.;
    let mut error = 0.;
    for v in a {
        let x = v / m;
        let y = x * x - error;
        let t = sum + y;
        error = (t - sum) - y;
        sum = t;
    }
    sum.sqrt() * m
}
type Basis = [V; 3];
fn project(a: V, b: Basis) -> V {
    b.map(|axis| dot(a, axis))
}
fn world([x, y, z]: V, [r, u, f]: Basis, eye: V) -> V {
    add(add(add(eye, mul(r, x)), mul(u, y)), mul(f, z))
}
struct Camera {
    w: usize,
    h: usize,
    near: f64,
    far: f64,
    room: bool,
    cut: Option<f64>,
    span: f64,
    eye: V,
    basis: Basis,
    axes: Basis,
}
impl Camera {
    fn dimension(c: &Value, key: &str) -> Result<usize> {
        let value = c[key].as_f64().ok_or("missing camera size")?;
        if value.fract() != 0. {
            return Err("fractional camera size".into());
        }
        Ok(value as usize)
    }
    fn read(c: &Value) -> Result<Self> {
        let vector = |name: &str| serde_json::from_value::<V>(c[name].clone());
        let eye = vector("position")?;
        let d = sub(vector("target")?, eye);
        let up = vector("up")?;
        let norm = |v: V| v.map(|x| x / hypot(v));
        let f = norm(d);
        let r = norm(cross(f, norm(up)));
        let basis = [r, norm(cross(r, f)), f];
        let f = unit(d);
        let r = unit(cross(f, up));
        let axes = [r, cross(r, f), f];
        let number = |name: &str| c[name].as_f64().ok_or("missing camera number");
        let room = c["projection"] == "perspective";
        let span = if room {
            let (s, t) = math::trig(number("verticalFovDeg")? * std::f64::consts::PI / 360.);
            2. * (s / t)
        } else {
            number("verticalSpanM")?
        };
        let (w, h) = (Self::dimension(c, "width")?, Self::dimension(c, "height")?);
        if !span.is_finite() || !axes.iter().flatten().all(|x| x.is_finite()) {
            return Err("invalid projection".into());
        }
        let (near, far) = (number("nearM")?, number("farM")?);
        if w == 0 || h == 0 || w > 4096 || h > 4096 || w * h > 4194304 || span <= 0. || near >= far
        {
            return Err("invalid camera".into());
        }
        Ok(Self {
            eye,
            axes,
            basis,
            room,
            cut: None,
            w,
            h,
            near,
            far,
            span,
        })
    }
    fn step(&self) -> f64 {
        self.span / self.h as f64
    }
    fn xy(&self, i: usize) -> (f64, f64) {
        (
            (i % self.w) as f64 + 0.5 - self.w as f64 / 2.,
            self.h as f64 / 2. - (i / self.w) as f64 - 0.5,
        )
    }
    fn depth(&self, p: &Pixel) -> f64 {
        self.near + p.code as f64 / 16777215. * (self.far - self.near)
    }
}
fn parallel<T: Send>(output: &mut [T], threads: usize, work: impl Fn(usize) -> T + Sync) {
    with_scratch(output, threads, |_: &mut (), i, slot| *slot = work(i));
}

fn with_scratch<T: Send, S: Default>(
    output: &mut [T],
    threads: usize,
    work: impl Fn(&mut S, usize, &mut T) + Sync,
) {
    let fill = |rows: &mut [T], start: usize| {
        let mut scratch = S::default();
        for (i, slot) in rows.iter_mut().enumerate() {
            work(&mut scratch, start + i, slot);
        }
    };
    if threads == 1 {
        fill(output, 0);
        return;
    }
    let chunk = output.len().div_ceil(threads).max(1);
    let fill = &fill;
    std::thread::scope(|scope| {
        for (k, rows) in output.chunks_mut(chunk).enumerate() {
            scope.spawn(move || fill(rows, k * chunk));
        }
    });
}
fn geometry(
    parts: &[Part],
    view: &Camera,
    light: &Camera,
    threads: usize,
    fast: bool,
) -> (Vec<Pixel>, Vec<Pixel>, Option<tree::Tree>) {
    let build = || tree::Tree::new(parts);
    let draw = || raster::passes(parts, view, light, threads, fast);
    if view.room && threads >= 3 {
        return std::thread::scope(|scope| {
            let tree = scope.spawn(build);
            let (pixels, shadow) = draw();
            (pixels, shadow, Some(tree.join().unwrap()))
        });
    }
    let (pixels, shadow) = draw();
    (pixels, shadow, view.room.then(build))
}

fn frame(data: &Value, view: &Camera) -> Result<(usize, usize)> {
    let w = usize::try_from(data["frame"]["width"].as_u64().ok_or("missing width")?)?;
    let h = usize::try_from(data["frame"]["height"].as_u64().ok_or("missing height")?)?;
    if (w, h) != (view.w, view.h)
        && (w.checked_mul(2), h.checked_mul(2)) != (Some(view.w), Some(view.h))
    {
        return Err("inconsistent frame".into());
    }
    Ok((w, h))
}

/// Resolved RGBA pixels and row-major entity IDs at camera resolution.
/// Each axis has `scale` samples per pixel. Backdrop samples have ID zero.
#[derive(Debug)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<[u8; 4]>,
    pub scale: usize,
    pub front: Vec<u32>,
}

/// Render packed parts without file I/O. Use `"raster":"banded"` for banded passes.
pub fn render(parts: &[u8], view: &[u8], threads: usize) -> Result<Frame> {
    if parts.len() > 256 << 20 || view.len() > 256 << 20 {
        return Err("input exceeds 256 MiB".into());
    }
    draw(parts, &serde_json::from_slice(view)?, threads)
}

fn draw(bytes: &[u8], data: &Value, threads: usize) -> Result<Frame> {
    if !(1..=256).contains(&threads) || (cfg!(target_arch = "wasm32") && threads != 1) {
        return Err("invalid thread count".into());
    }
    let mut view = Camera::read(&data["camera"])?;
    let light = Camera::read(&data["lightCamera"])?;
    let (w, h) = frame(data, &view)?;
    if let Some(y) = data.get("cutY") {
        if view.room {
            return Err("cutY requires an orthographic camera".into());
        }
        view.cut = Some(y.as_f64().ok_or("invalid cutY")?);
    }
    let mut parts = mesh::read(bytes)?;
    if let Some(y) = view.cut {
        for part in &mut parts {
            let points = &part.points;
            part.faces
                .retain(|ids| ids.iter().any(|&i| points[i][1] < y));
        }
    }
    let fast = data["raster"] == "banded";
    let (pixels, shadow, tree) = geometry(&parts, &view, &light, threads, fast);
    let sky = tree.map(|tree| sky::sample(tree, &view, &pixels, threads));
    let pass = shade::Pass {
        view: &view,
        light: &light,
        pixels: &pixels,
        shadow: &shadow,
        sky: sky.as_deref(),
    };
    Ok(Frame {
        width: w,
        height: h,
        rgba: pass.resolve(w, h, threads),
        scale: view.w / w,
        front: pixels.iter().map(|p| p.front).collect(),
    })
}

#[cfg(test)]
mod tests;
