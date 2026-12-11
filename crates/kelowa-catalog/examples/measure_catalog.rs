//! Measure parsing of a real compressed AppStream catalog.
//! Run with: cargo run --release -p kelowa-catalog --example measure_catalog -- PATH

use std::fs::File;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .ok_or("missing AppStream gzip path")?;
    let file = File::open(&path)?;
    let started = Instant::now();
    let entries = kelowa_catalog::flathub::parse_flathub(file)?;
    let elapsed = started.elapsed();
    let high_water_kib = std::fs::read_to_string("/proc/self/status")?
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:").map(str::trim))
        .unwrap_or("unavailable")
        .to_string();
    println!(
        "entries={} elapsed_ms={} vmhwm={high_water_kib}",
        entries.len(),
        elapsed.as_millis()
    );
    Ok(())
}
