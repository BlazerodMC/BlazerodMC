//! `MinecraftServer.warnOnLowDiskSpace`: whether the disk of the world is nearly full, looked at
//! after an autosave and when a chunk cannot be read or written, which is also reported in a file
//! of `debug/` (`storeChunkIoError`).

use std::fmt::Display;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
#[cfg(test)]
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicUsize, Ordering};

use blazerod_world::ChunkPos;

use crate::report;

/// `storeChunkIoError`: with less than this many bytes left, no report is written.
const NO_REPORT: u64 = 8192;
/// `LevelStorageAccess.checkForLowDiskSpace`: below this many bytes.
const LOW: u64 = 64 << 20;

pub struct Disk {
    folder: PathBuf,
    /// The directory of the server, whose `debug/` takes the reports.
    server: OnceLock<PathBuf>,
    /// The warnings the players have not been sent yet: the tick sends them.
    warnings: AtomicUsize,
    /// What tests say is left, in place of the disk's own answer.
    #[cfg(test)]
    pub left: AtomicU64,
    /// The same for the disk of the reports.
    #[cfg(test)]
    pub report_left: AtomicU64,
}

impl Disk {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            server: OnceLock::new(),
            warnings: AtomicUsize::new(0),
            #[cfg(test)]
            left: AtomicU64::new(u64::MAX),
            #[cfg(test)]
            report_left: AtomicU64::new(u64::MAX),
        }
    }

    fn usable(&self) -> io::Result<u64> {
        #[cfg(test)]
        {
            let left = self.left.load(Ordering::Relaxed);
            if left != u64::MAX {
                return Ok(left);
            }
        }
        fs4::available_space(&self.folder)
    }

    pub fn report_in(&self, server: &Path) {
        let _ = self.server.set(server.to_owned());
    }

    /// `reportChunkLoadFailure` and `reportChunkSaveFailure`: `what` is `load` or `save`, and
    /// `storage` is `chunk` or `entities`.
    pub fn chunk_failed(&self, what: &str, storage: &str, pos: ChunkPos, error: &dyn Display) {
        let description = format!("Chunk {what} failure");
        self.report(&description, &error.to_string(), storage, pos);
    }

    /// `reportMisplacedChunk`: the file of `pos` says it holds `stored`.
    pub fn chunk_misplaced(&self, storage: &str, stored: ChunkPos, pos: ChunkPos) {
        let detail = format!(
            "Retrieved chunk position [{}, {}] does not match requested [{}, {}]\n\n\
             -- Misplaced Chunk --\nDetails:\n\tStored Position: [{}, {}]",
            stored.x, stored.z, pos.x, pos.z, stored.x, stored.z
        );
        self.report("Chunk found in invalid location", &detail, storage, pos);
    }

    /// `storeChunkIoError`, then `warnOnLowDiskSpace`.
    fn report(&self, description: &str, detail: &str, storage: &str, pos: ChunkPos) {
        if let Some(server) = self.server.get() {
            let folder = server.join("debug");
            match std::fs::create_dir_all(&folder) {
                // The room is that of the disk which takes the report, not of the world's.
                Ok(())
                    if self
                        .report_room(&folder)
                        .is_ok_and(|bytes| bytes < NO_REPORT) =>
                {
                    log::warn!("Not storing chunk IO report due to low space");
                }
                Ok(()) => {
                    let level = self.folder.file_name().unwrap_or_default();
                    let level = sanitized(&level.to_string_lossy());
                    let saved = report::save_chunk_failure(
                        &folder,
                        &level,
                        description,
                        detail,
                        storage,
                        pos,
                    );
                    match saved {
                        Ok(path) => log::info!("Saved details to {}", path.display()),
                        Err(error) => log::warn!("Failed to store chunk IO exception: {error}"),
                    }
                }
                Err(error) => log::warn!("Failed to store chunk IO exception: {error}"),
            }
        }
        self.check();
    }

    fn report_room(&self, folder: &Path) -> io::Result<u64> {
        #[cfg(test)]
        {
            let left = self.report_left.load(Ordering::Relaxed);
            if left != u64::MAX {
                return Ok(left);
            }
        }
        fs4::available_space(folder)
    }

    /// Warns if little is left. As in vanilla, a disk which cannot be asked is not low.
    pub fn check(&self) {
        if self.usable().is_ok_and(|bytes| bytes < LOW) {
            log::warn!("Low disk space! Might not be able to save the world.");
            self.warnings.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The warnings since the last call.
    pub fn take_warnings(&self) -> usize {
        self.warnings.swap(0, Ordering::Relaxed)
    }
}

/// `FileUtil.sanitizeName`.
fn sanitized(name: &str) -> String {
    const ILLEGAL: [char; 16] = [
        '/', '\n', '\r', '\t', '\0', '\x0c', '`', '?', '*', '\\', '<', '>', '|', '"', ':', '.',
    ];
    name.replace(ILLEGAL, "_")
}

/// The reports written in `debug/` of `server`.
#[cfg(test)]
pub fn reports(server: &Path) -> Vec<String> {
    let Ok(files) = std::fs::read_dir(server.join("debug")) else {
        return Vec::new();
    };
    files
        .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disk_is_low_under_64_mebibytes() {
        let disk = Disk::new(std::env::temp_dir());
        for (left, warnings) in [(LOW, 0), (LOW - 1, 1), (0, 1)] {
            disk.left.store(left, Ordering::Relaxed);
            disk.check();
            assert_eq!(disk.take_warnings(), warnings, "{left}");
        }
        assert_eq!(disk.take_warnings(), 0);
    }

    #[test]
    fn a_chunk_failure_is_reported_unless_the_disk_is_full() {
        let server = crate::test_dir("disk-report");
        let disk = Disk::new(server.join("my.world"));
        disk.report_in(&server);
        let pos = ChunkPos { x: -3, z: 7 };
        let reports = || std::fs::read_dir(server.join("debug")).map(|d| d.collect::<Vec<_>>());
        disk.report_left.store(NO_REPORT - 1, Ordering::Relaxed);
        disk.chunk_failed("save", "entities", pos, &"no room");
        assert!(reports().is_ok_and(|reports| reports.is_empty()));
        // The disk of the world being full does not count.
        disk.left.store(0, Ordering::Relaxed);
        disk.report_left.store(NO_REPORT, Ordering::Relaxed);
        disk.chunk_failed("save", "entities", pos, &"no room");
        let [report] = <[_; 1]>::try_from(reports().unwrap()).unwrap();
        let report = report.unwrap().path();
        let name = report.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("chunk-my_world-"), "{name}");
        assert!(name.ends_with("-server.txt"), "{name}");
        let text = std::fs::read_to_string(&report).unwrap();
        for line in [
            "---- Minecraft Chunk IO Error Report ----",
            "Description: Chunk save failure",
            "no room",
            "\tLevel: my_world",
            "\tDimension: minecraft:overworld",
            "\tStorage: entities",
            "\tPosition: [-3, 7]",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}: {text}");
        }
        std::fs::remove_dir_all(server).unwrap();
    }

    #[test]
    fn a_world_name_is_sanitized_as_vanilla_does() {
        assert_eq!(
            sanitized("a.b:c*d?e<f>g|h\\i`j\"k l-m"),
            "a_b_c_d_e_f_g_h_i_j_k l-m"
        );
        assert_eq!(sanitized("\n\r\t\0\x0c/"), "______");
    }

    #[test]
    fn the_disk_itself_is_asked() {
        assert!(
            Disk::new(std::env::temp_dir())
                .usable()
                .is_ok_and(|b| b > 0)
        );
    }
}
