// Native oracle for the Node fixture and serial timing runs.
// Exclude file I/O and output serialization from the render interval.
use aich_render::{input, preview, Result};
use std::{env, io::Write, time::Instant};

fn main() -> Result<()> {
    let args: Vec<_> = env::args().collect();
    let parts = input(&args[1])?;
    let view = input(&args[2])?;
    let threads = args[3].parse()?;
    let start = Instant::now();
    let frame = preview::render(&parts, &view, threads)?;
    let elapsed = start.elapsed().as_secs_f64() * 1000.;
    if args.len() == 4 {
        println!("{elapsed}");
        return Ok(());
    }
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
