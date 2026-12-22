// Packed preview renderer.
// Only the WebAssembly build exposes the transfer buffers.
pub mod preview;
pub mod vector;
#[cfg(target_arch = "wasm32")]
mod wasm;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
