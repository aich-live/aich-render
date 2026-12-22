// Packed preview renderer and shared command-line input limit.
// Only the WebAssembly build exposes the transfer buffers.
pub mod preview;
pub mod vector;
#[cfg(target_arch = "wasm32")]
mod wasm;

use std::{fs, io::Read};
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub fn input(path: &str) -> Result<Vec<u8>> {
    const LIMIT: u64 = 256 << 20;
    let mut data = vec![];
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > LIMIT {
        return Err("input exceeds 256 MiB".into());
    }
    Ok(data)
}
