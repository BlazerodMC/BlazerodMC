//! Crash reports, written to `crash-reports/` like vanilla's `CrashReport`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use blazerod_world::ChunkPos;

use crate::tick::{Host, TickTimes};

/// `--serverId`, which names the server in its crash reports and nowhere else.
pub static SERVER_ID: OnceLock<String> = OnceLock::new();

/// Java's `%.Nf` of a positive `float`: a tie of the shortest decimal form rounds up,
/// where `{:.N}` rounds to even.
pub fn java_fixed(value: f32, decimals: u32) -> String {
    let text = f64::from(value).to_string();
    let (integer, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let digit = |i: u32| fraction.as_bytes().get(i as usize).map_or(0, |b| b - b'0');
    let scale = 10u64.pow(decimals);
    let kept = (0..decimals).fold(0, |n, i| n * 10 + u64::from(digit(i)));
    let scaled =
        integer.parse::<u64>().unwrap_or(0) * scale + kept + u64::from(digit(decimals) >= 5);
    let width = decimals as usize;
    format!("{}.{:0width$}", scaled / scale, scaled % scale)
}

pub fn save(
    dir: &Path,
    description: &str,
    details: &str,
    times: &TickTimes,
) -> io::Result<PathBuf> {
    // Milliseconds, as `/tick query` writes them.
    let [p50, p95, p99] = times.percentiles().map(|n| java_fixed(n as f32 / 1e6, 1));
    let now = chrono::Local::now();
    let id = SERVER_ID.get().map(|id| format!("Server Id: {id}\n"));
    let id = id.unwrap_or_default();
    let folder = dir.join("crash-reports");
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(now.format("crash-%Y-%m-%d_%H.%M.%S-server.txt").to_string());
    let report = format!(
        "---- Minecraft Crash Report ----\nTime: {}\nDescription: {description}\n\n{details}\n\n\
         -- Performance stats --\nLast 100 ticks: P50: {p50}ms P95: {p95}ms P99: {p99}ms\n\n\
         -- System Details --\nServer: BlazerodMC {}\nOperating System: {} ({})\nCPUs: {}\n{id}",
        now.format("%Y-%m-%d %H:%M:%S"),
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::available_parallelism().map_or(0, |n| n.get()),
    );
    std::fs::write(&path, report)?;
    Ok(path)
}

/// `chunk-<level>-<time>-server.txt` in `folder`, the report of a chunk which cannot be read or
/// written, or is not the one asked for.
pub fn save_chunk_failure(
    folder: &Path,
    level: &str,
    description: &str,
    detail: &str,
    storage: &str,
    pos: ChunkPos,
) -> io::Result<PathBuf> {
    let now = chrono::Local::now();
    let time = now.format("%Y-%m-%d_%H.%M.%S");
    let path = folder.join(format!("chunk-{level}-{time}-server.txt"));
    let report = format!(
        "---- Minecraft Chunk IO Error Report ----\nTime: {}\nDescription: {description}\n\n\
         {detail}\n\n-- Chunk Info --\nDetails:\n\tLevel: {level}\n\
         \tDimension: minecraft:overworld\n\tStorage: {storage}\n\tPosition: [{}, {}]\n",
        now.format("%Y-%m-%d %H:%M:%S"),
        pos.x,
        pos.z,
    );
    std::fs::write(&path, report)?;
    Ok(path)
}

pub fn announce(host: &impl Host, saved: io::Result<PathBuf>) {
    match saved {
        Ok(path) => host.error(&format!(
            "This crash report has been saved to: {}",
            std::path::absolute(&path).unwrap_or(path).display()
        )),
        Err(error) => host.error(&format!(
            "We were unable to save this crash report to disk: {error}"
        )),
    }
}

#[cfg(test)]
mod tests {
    /// `String.format` of Java 25 for these numbers of nanoseconds.
    #[test]
    fn rounds_like_java() {
        for (nanos, seconds, millis) in [
            (125_000_000_i64, "0.13", "125.0"),
            (1_005_000_000, "1.00", "1005.0"),
            (2_675_000_000, "2.67", "2675.0"),
            (60_125_000_000, "60.13", "60125.0"),
            (999_999_999, "1.00", "1000.0"),
            (150_000, "0.00", "0.2"),
            (250_000, "0.00", "0.3"),
            (0, "0.00", "0.0"),
        ] {
            assert_eq!(super::java_fixed(nanos as f32 / 1e9, 2), seconds, "{nanos}");
            assert_eq!(super::java_fixed(nanos as f32 / 1e6, 1), millis, "{nanos}");
        }
    }
}
