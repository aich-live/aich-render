// Keep the reference RGBA8 scanlines and identity text independent of compression.
// The existing png dependency handles DEFLATE and chunk checksums in Rust.
use super::Result;

pub fn encode(w: usize, h: usize, identity: &str, pixels: &[[u8; 4]]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_filter(png::FilterType::NoFilter);
    encoder.set_compression(png::Compression::Fast);
    encoder.add_text_chunk("Aich reference".into(), identity.into())?;
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels.as_flattened())?;
    writer.finish()?;
    Ok(out)
}
