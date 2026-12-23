// Decode little-endian primitive records.
// Preserve original attribute precision and interpolate before transforming normals.
use super::*;
use std::io::Read;
use std::sync::{Arc, OnceLock};
pub struct Part {
    pub id: u32,
    pub blend: u32,
    pub cutoff: f64,
    pub points: Vec<V>,
    pub faces: Vec<[usize; 3]>,
    normals: Vec<V>,
    matrix: [f64; 11],
    factor: [f64; 4],
    uv: Vec<[f64; 2]>,
    color: Vec<[f64; 4]>,
    size: [usize; 2],
    wrap: [u32; 2],
    rgba: Arc<[u8]>,
    finish: Option<Arc<finish::Map>>,
    base: [f64; 4],
    tinted: OnceLock<Box<[[u8; 3]; 256]>>,
}
fn take<const N: usize>(data: &mut &[u8]) -> Result<[u8; N]> {
    let mut bytes = [0; N];
    data.read_exact(&mut bytes)?;
    Ok(bytes)
}
fn attributes<const N: usize>(data: &mut &[u8], count: usize) -> Result<Vec<[f64; N]>> {
    if count > data.len() / (4 * N) {
        return Err("short attributes".into());
    }
    let mut values = vec![[0.; N]; count];
    for row in &mut values {
        for v in row {
            *v = f32::from_le_bytes(take(data)?) as f64;
            if !v.is_finite() {
                return Err("non-finite attribute".into());
            }
        }
    }
    Ok(values)
}
fn transform(m: &[f64], p: V) -> V {
    from_fn(|i| dot([m[i], m[i + 4], m[i + 8]], p))
}
pub fn read(mut data: &[u8]) -> Result<Vec<Part>> {
    let mut parts = vec![];
    while !data.is_empty() {
        let part = primitive(&mut data, &parts)?;
        parts.push(part);
    }
    Ok(parts)
}
// Flags 3 and 4 parallel inline and shared textures, exclusively for filtered finishes.
type Texture = (Arc<[u8]>, Option<Arc<finish::Map>>);
fn texture(data: &mut &[u8], parts: &[Part], flag: u32, size: [usize; 2]) -> Result<Texture> {
    let filtered = matches!(flag, 3 | 4);
    if flag > 4 || (filtered && (size[0] != size[1] || !size[0].is_power_of_two())) {
        return Err("invalid texture header".into());
    }
    if matches!(flag, 2 | 4) {
        let index = u32::from_le_bytes(take(data)?) as usize;
        let source = parts.get(index).ok_or("invalid texture reference")?;
        if source.size != size || source.rgba.is_empty() || filtered != source.finish.is_some() {
            return Err("texture reference mismatch".into());
        }
        return Ok((source.rgba.clone(), source.finish.clone()));
    }
    let len = size[0] * size[1] * 4;
    let (bytes, rest) = (*data).split_at_checked(len).ok_or("short texture")?;
    *data = rest;
    let map = filtered.then(|| Arc::new(finish::Map::new(bytes, size[0])));
    Ok((Arc::from(bytes), map))
}
fn indices(data: &mut &[u8], k: u32, n: usize) -> Result<Vec<[usize; 3]>> {
    if k as usize > data.len() / 4 {
        return Err("short index buffer".into());
    }
    let mut faces = vec![[0; 3]; k as usize / 3];
    for face in &mut faces {
        for i in face {
            *i = u32::from_le_bytes(take(data)?) as usize;
            if *i >= n {
                return Err("invalid vertex index".into());
            }
        }
    }
    Ok(faces)
}
fn primitive(data: &mut &[u8], parts: &[Part]) -> Result<Part> {
    let mut header = [0u32; 10];
    for x in &mut header {
        *x = u32::from_le_bytes(take(data)?);
    }
    let [id, n, k, flag, color, blend, w, h, s, t] = header;
    let n = n as usize;
    if k % 3 != 0 || k > 3000000 || w > 2048 || h > 2048 || id == 0 {
        return Err("invalid primitive".into());
    }
    let mut params = [0.; 32];
    for x in &mut params {
        *x = f64::from_le_bytes(take(data)?);
    }
    if !params.iter().all(|v| v.is_finite()) || color > 1 || blend > 2 {
        return Err("invalid material or transform".into());
    }
    let factor: [f64; 4] = params[..4].try_into()?;
    let m = &params[5..21];
    let mut points = attributes(data, n)?;
    for p in &mut points {
        *p = add(transform(m, *p), [m[12], m[13], m[14]]);
    }
    let normals = attributes(data, n)?;
    let faces = indices(data, k, n)?;
    let uv = attributes(data, if flag != 0 { n } else { 0 })?;
    let color = attributes(data, if color != 0 { n } else { 0 })?;
    let (rgba, finish) = texture(data, parts, flag, [w as usize, h as usize])?;
    let base = [srgb(factor[0]), srgb(factor[1]), srgb(factor[2]), factor[3]];
    Ok(Part {
        id,
        blend,
        cutoff: params[4],
        points,
        faces,
        normals,
        matrix: params[21..].try_into()?,
        factor,
        uv,
        color,
        size: [w as usize, h as usize],
        wrap: [s, t],
        rgba,
        finish,
        base,
        tinted: OnceLock::new(),
    })
}
pub fn srgb(x: f64) -> f64 {
    let x = x.clamp(0., 1.);
    math::round(
        255. * if x <= 0.0031308 {
            12.92 * x
        } else {
            1.055 * math::pow(x, 1. / 2.4) - 0.055
        },
    )
}
pub fn linear(b: u8) -> f64 {
    let x = b as f64 / 255.;
    if x <= 0.04045 {
        x / 12.92
    } else {
        math::pow((x + 0.055) / 1.055, 2.4)
    }
}
fn interp<const N: usize>(values: &[[f64; N]], ids: [usize; 3], weights: V) -> [f64; N] {
    from_fn(|i| dot(ids.map(|j| values[j][i]), weights))
}
impl Part {
    // Vertex colours identify planting in the cutout fixtures.
    pub fn planting(&self) -> bool {
        !self.color.is_empty()
    }
    pub fn normal(&self, ids: [usize; 3], weights: V, basis: Basis) -> [u8; 3] {
        let n = transform(&self.matrix, interp(&self.normals, ids, weights));
        let len = hypot(n);
        let [x, y, z] = project(n, basis);
        [x, y, -z].map(|v| {
            math::round(127.5 * (1. + (v / if len == 0. { 1. } else { len }).clamp(-1., 1.))) as u8
        })
    }
    // Without vertex colours the same factor and byte always give the same display level.
    fn tint(&self) -> &[[u8; 3]; 256] {
        self.tinted.get_or_init(|| {
            Box::new(from_fn(|byte| {
                let x = linear(byte as u8);
                from_fn(|i| srgb(self.factor[i] * x) as u8)
            }))
        })
    }
    fn texel(&self, at: usize) -> [f64; 4] {
        let table = self.tint();
        let rgb = |i: usize| table[self.rgba[at + i] as usize][i] as f64;
        let alpha = self.factor[3] * (self.rgba[at + 3] as f64 / 255.);
        [rgb(0), rgb(1), rgb(2), alpha]
    }
    pub fn has_finish(&self) -> bool {
        self.finish.is_some()
    }
    pub fn gradient(&self, ids: [usize; 3], face: [V; 3], step: f64) -> Option<finish::Gradient> {
        self.finish.as_ref()?;
        let uv = ids.map(|i| self.uv[i]);
        Some(finish::Gradient::new(face, uv, self.size[0] as f64 * step))
    }
    pub fn filtered(&self, ids: [usize; 3], weights: V, footprint: finish::Footprint) -> [f64; 4] {
        let uv = interp(&self.uv, ids, weights);
        let byte = self.finish.as_ref().unwrap().sample(uv, footprint);
        let [r, g, b] = self.tint()[byte];
        [r as f64, g as f64, b as f64, self.factor[3]]
    }
    fn offset(&self, ids: [usize; 3], weights: V) -> usize {
        let uv = interp(&self.uv, ids, weights);
        let [x, y] = [0, 1].map(|i| {
            let u = uv[i];
            let local = match self.wrap[i] {
                33071 => u.clamp(0., 1.),
                33648 if u.floor() % 2. != 0. => 1. - (u - u.floor()),
                _ => u - u.floor(),
            };
            (self.size[i] - 1).min((local * self.size[i] as f64) as usize)
        });
        4 * (x + self.size[0] * y)
    }
    pub fn alpha(&self, ids: [usize; 3], weights: V) -> f64 {
        let mut a = self.factor[3];
        if !self.color.is_empty() {
            a *= dot(ids.map(|i| self.color[i][3]), weights);
        }
        if !self.rgba.is_empty() && !self.uv.is_empty() {
            a *= self.rgba[self.offset(ids, weights) + 3] as f64 / 255.;
        }
        a
    }
    // The camera alpha of every point, if texels and vertex colours cannot change it.
    pub fn flat_alpha(&self) -> Option<f64> {
        let texture = !self.rgba.is_empty() && !self.uv.is_empty();
        (self.has_finish() || (!texture && self.color.is_empty())).then_some(self.factor[3])
    }
    // Filtered finishes take alpha solely from the material.
    pub fn camera_alpha(&self, ids: [usize; 3], weights: V) -> f64 {
        if self.has_finish() {
            self.factor[3]
        } else {
            self.alpha(ids, weights)
        }
    }
    pub fn colour(&self, ids: [usize; 3], weights: V) -> [f64; 4] {
        let texture = !self.rgba.is_empty() && !self.uv.is_empty();
        if !texture && self.color.is_empty() {
            return self.base;
        }
        let color = if self.color.is_empty() {
            [1.; 4]
        } else {
            interp(&self.color, ids, weights)
        };
        let mut sample = [1.; 4];
        if texture {
            let at = self.offset(ids, weights);
            if self.color.is_empty() {
                return self.texel(at);
            }
            let alpha = self.factor[3] * color[3] * (self.rgba[at + 3] as f64 / 255.);
            if alpha < self.cutoff {
                return [0., 0., 0., alpha];
            }
            static LINEAR: OnceLock<[f64; 256]> = OnceLock::new();
            let table = LINEAR.get_or_init(|| from_fn(|i| linear(i as u8)));
            sample = from_fn(|i| {
                if i == 3 {
                    self.rgba[at + i] as f64 / 255.
                } else {
                    table[self.rgba[at + i] as usize]
                }
            });
        }
        from_fn(|i| {
            let x = self.factor[i] * color[i] * sample[i];
            if i == 3 {
                x
            } else {
                srgb(x)
            }
        })
    }
}
