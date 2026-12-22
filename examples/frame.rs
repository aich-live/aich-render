// Read a little-endian scene length, scene bytes and JSON from stdin.
// Write dimensions, scale, RGBA and little-endian IDs for frame comparisons.
use aich_render::{preview, Result};
use std::io::{Read, Write};

fn main() -> Result<()> {
    let mut input = std::io::stdin().lock();
    let mut length = [0; 4];
    input.read_exact(&mut length)?;
    let size = u32::from_le_bytes(length) as usize;
    let mut bytes = Vec::new();
    input.take(512 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
    let (parts, view) = bytes.split_at_checked(size).ok_or("short scene")?;
    let frame = preview::render(parts, view, 3)?;
    let mut out = std::io::stdout().lock();
    for field in [frame.width, frame.height, frame.scale] {
        out.write_all(&(field as u32).to_le_bytes())?;
    }
    out.write_all(frame.rgba.as_flattened())?;
    for id in frame.front {
        out.write_all(&id.to_le_bytes())?;
    }
    Ok(())
}
