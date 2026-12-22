// Template preview entry point. Camera, mesh and identity come from the pinned exporter.
// Keep all scene arithmetic in doubles until an explicit raster storage boundary.
mod finish;
mod image;
mod math;
mod mesh;
mod raster;
mod shade;
mod sky;
mod tree;
use crate::{
    input,
    vector::{cross, dot, sub, V},
    Result,
};
use mesh::Part;
use raster::Pixel;
use serde_json::Value;
use std::{array::from_fn, path::Path};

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
    if threads == 1 {
        for (i, slot) in output.iter_mut().enumerate() {
            *slot = work(i);
        }
        return;
    }
    let chunk = output.len().div_ceil(threads).max(1);
    let work = &work;
    std::thread::scope(|scope| {
        for (k, rows) in output.chunks_mut(chunk).enumerate() {
            scope.spawn(move || {
                for (j, v) in rows.iter_mut().enumerate() {
                    *v = work(k * chunk + j);
                }
            });
        }
    });
}
#[cfg(target_arch = "wasm32")]
fn stage<T>(_: &str, work: impl FnOnce() -> T) -> T {
    work()
}
#[cfg(not(target_arch = "wasm32"))]
fn stage<T>(name: &str, work: impl FnOnce() -> T) -> T {
    let start = std::time::Instant::now();
    let result = work();
    if std::env::var_os("AICH_PREVIEW_TIMINGS").is_some() {
        eprintln!(
            "preview {name} {:.3}",
            start.elapsed().as_secs_f64() * 1000.
        );
    }
    result
}

fn geometry(
    parts: &[Part],
    view: &Camera,
    light: &Camera,
    threads: usize,
    fast: bool,
) -> (Vec<Pixel>, Vec<Pixel>, Option<tree::Tree>) {
    let build = || stage("tree", || tree::Tree::new(parts));
    let draw = || {
        stage("raster", || {
            raster::passes(parts, view, light, threads, fast)
        })
    };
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

/// Render packed parts without file I/O. The view selects P2 with `"packing":"p2"`.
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
    let mut parts = stage("load", || mesh::read(bytes))?;
    if let Some(y) = view.cut {
        for part in &mut parts {
            let points = &part.points;
            part.faces
                .retain(|ids| ids.iter().any(|&i| points[i][1] < y));
        }
    }
    let fast = data["packing"] == "p2";
    let (pixels, shadow, tree) = stage("geometry", || {
        geometry(&parts, &view, &light, threads, fast)
    });
    let sky = tree.map(|tree| stage("sky", || sky::sample(&tree, &view, &pixels, threads)));
    let pass = shade::Pass {
        view: &view,
        light: &light,
        pixels: &pixels,
        shadow: &shadow,
        sky: sky.as_deref(),
    };
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("AICH_PREVIEW_FOLIAGE").is_some() {
        pass.report(true);
        pass.report(false);
    }
    Ok(Frame {
        width: w,
        height: h,
        rgba: stage("resolve", || pass.resolve(w, h, threads)),
        scale: view.w / w,
        front: pixels.iter().map(|p| p.front).collect(),
    })
}

pub fn run(args: &[String]) -> Result<()> {
    if args.len() != 5 || args[3] != "--threads" {
        return Err("usage: aich-render preview VIEW.json --threads N".into());
    }
    let threads = args[4].parse::<usize>()?;
    let file = Path::new(&args[2]);
    let mut data: Value = serde_json::from_slice(&input(&args[2])?)?;
    let identity = data["identity"]
        .as_str()
        .ok_or("missing identity")?
        .to_owned();
    if data.get("packing").is_none() {
        let phase = serde_json::from_str::<Value>(&identity).unwrap_or_default();
        if phase["phase"].as_str().is_some_and(|p| p.starts_with("P2")) {
            data["packing"] = "p2".into();
        }
    }
    let path = file.with_file_name("parts.bin");
    let frame = draw(&input(path.to_str().ok_or("bad path")?)?, &data, threads)?;
    stage("png", || {
        std::fs::write(
            file.with_extension("rust.png"),
            image::encode(frame.width, frame.height, &identity, &frame.rgba)?,
        )?;
        Ok(())
    })
}

#[cfg(test)]
mod tests;
