//! The files and the threads of the dimensions beside the one in the fields of [`Players`],
//! which follow those of the game (`Game::swap_level`): a dimension is exchanged in for its
//! turn, both at once, and what is written for one serves for every one.

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use blazerod_game::game::{Opened, Opener};
use blazerod_game::generation::{Generator, NoiseGenerator};
use blazerod_nbt::Tag;
use blazerod_world::region::Compression;
use blazerod_world::save::WorldDir;

use super::Players;

pub(super) const NETHER: &str = "minecraft:the_nether";

/// Lets the tests of the binary go to a Nether which is not whole: a debug build alone reads
/// it.
const TEST_NETHER: &str = "BLAZEROD_TEST_NETHER";

/// Whether players may go to a Nether whose land lacks `missing`: a chunk of it carries no
/// mark of that and is never finished later, so nobody makes one before nothing is missing.
pub(super) fn nether_is_open(missing: &[String]) -> bool {
    missing.is_empty() || cfg!(debug_assertions) && std::env::var_os(TEST_NETHER).is_some()
}

pub(super) const END: &str = "minecraft:the_end";

/// What the End lacks beside its land, which its generator names as missing (#1347): one line
/// each, struck by the pull request which brings it. The End is not opened while one stands.
pub(super) const END_LACKS: &[(&str, &str)] = &[
    (
        "end portal",
        "its block takes nobody to the obsidian platform",
    ),
    (
        "return",
        "nothing brings back to the respawn point, with the credits",
    ),
    (
        "things through the portal",
        "items, creatures and vehicles stay on their side",
    ),
    ("end gateways", "their block moves nobody"),
    ("ender dragon", "there is none"),
    ("end crystals", "the spikes have none"),
    ("boss bar", "the dragon's is not sent"),
    ("exit podium", "there is none to go back by"),
    ("dragon egg", "a first kill leaves none"),
    ("gateway after a kill", "none is made"),
    (
        "respawning the dragon",
        "crystals on the podium bring none back",
    ),
    ("fight's saved data", "the fight is forgotten at a stop"),
    (
        "shulkers",
        "end cities are placed once, their shulkers with them",
    ),
    (
        "locate",
        "/locate searches the overworld's land for the End",
    ),
];

/// Lets the tests of the binary go to an End which is not whole, as [`TEST_NETHER`] does.
const TEST_END: &str = "BLAZEROD_TEST_END";

/// Whether players may go to an End whose land lacks `missing` and which lacks `lacks`
/// besides: both empty.
pub(super) fn end_is_open(missing: &[String], lacks: &[(&str, &str)]) -> bool {
    missing.is_empty() && lacks.is_empty()
        || cfg!(debug_assertions) && std::env::var_os(TEST_END).is_some()
}

use crate::chunks::{Saver, Source};
use crate::disk::Disk;
use crate::entities::EntityFiles;
use crate::light::Light;

/// What one dimension is loaded from and saved to.
pub(super) struct Files {
    pub(super) dimension: &'static str,
    source: Arc<Source>,
    light: Light,
    saver: Saver,
    entity_files: EntityFiles,
}

impl Files {
    #[cfg(test)]
    pub(super) fn saver(&self) -> &Saver {
        &self.saver
    }
}

/// What the files of a dimension are opened with.
struct Site {
    dir: Arc<WorldDir>,
    disk: Arc<Disk>,
    compression: Compression,
    sync: bool,
}

impl Site {
    /// [`Self::files`] for the game, which is told no if they cannot be opened.
    fn prepare(
        &self,
        prepared: &Mutex<Vec<Files>>,
        name: &'static str,
        generator: impl Generator + 'static,
        noise: Option<Arc<NoiseGenerator>>,
    ) -> Option<Opened> {
        match self.files(name, generator, noise) {
            Ok((files, Saved { border, tickets })) => {
                lock(prepared).push(files);
                Some(Opened { border, tickets })
            }
            Err(error) => {
                log::error!("{name} cannot be opened: {error}");
                None
            }
        }
    }

    /// The files and the threads of the dimension `name`, and what its saved data holds.
    fn files(
        &self,
        name: &'static str,
        generator: impl Generator + 'static,
        noise: Option<Arc<NoiseGenerator>>,
    ) -> io::Result<(Files, Saved)> {
        let folder = self.dir.dimension_dir(name).map_err(io::Error::other)?;
        writable(&folder)?;
        let disk = self.disk.clone();
        let source = Source::of_dimension(&self.dir, name, generator, disk.clone());
        let source = Arc::new(source.map_err(io::Error::other)?);
        let mut border = None;
        super::load_world_state(
            &self.dir,
            Some(name),
            crate::storage::WORLD_BORDER,
            "The border settings",
            |data| {
                border = Some(data.clone());
                blazerod_game::game::border_is_read(data)
            },
        )?;
        let mut tickets = None;
        super::load_world_state(
            &self.dir,
            Some(name),
            crate::storage::CHUNK_TICKETS,
            "The forced chunks",
            |data| {
                tickets = Some(data.clone());
                blazerod_game::game::chunk_tickets_are_read(data)
            },
        )?;
        let (compression, sync) = (self.compression, self.sync);
        let saver = Saver::start(&source, compression, sync)?;
        // Before the light thread, which asks the generation for its chunks.
        if let Some(noise) = noise {
            source.start_generation(noise, Some(saver.handle()))?;
        }
        let files = Files {
            dimension: name,
            light: Light::start(&source)?,
            saver,
            entity_files: EntityFiles::start(folder.join("entities"), compression, sync, disk)?,
            source,
        };
        Ok((files, Saved { border, tickets }))
    }
}

/// The saved data of a dimension which the game reads when it opens it.
struct Saved {
    border: Option<Tag>,
    tickets: Option<Tag>,
}

/// Whether something can be written where a dimension keeps its files: a folder which cannot
/// be made or a disk which refuses is found before anybody goes there.
fn writable(folder: &Path) -> io::Result<()> {
    for child in ["region", "entities", "poi", "data"] {
        let child = folder.join(child);
        std::fs::create_dir_all(&child)?;
        let probe = child.join(".probe");
        std::fs::write(&probe, [0])?;
        std::fs::remove_file(probe)?;
    }
    Ok(())
}

fn lock(prepared: &Mutex<Vec<Files>>) -> std::sync::MutexGuard<'_, Vec<Files>> {
    prepared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Players {
    /// Opens the dimension `name`, made of `generator` where nothing is saved: its threads,
    /// its files where vanilla has them and its border. Nothing happens if it is open. It is
    /// closed as soon as nothing is in it: who opens it puts a ticket there at once.
    #[cfg(test)]
    pub(super) fn open_dimension(
        &mut self,
        name: &'static str,
        generator: impl Generator + 'static,
    ) -> io::Result<()> {
        self.open(name, generator, None)
    }

    /// The nether can be opened from now on, made of `noise`.
    pub(super) fn offer_nether(&mut self, noise: Option<Arc<NoiseGenerator>>) {
        self.offer(NETHER, noise);
    }

    /// The dimension `name` can be opened from now on, made of `noise`.
    pub(super) fn offer(&mut self, name: &'static str, noise: Option<Arc<NoiseGenerator>>) {
        let noise_sea_level = noise.as_ref().map(|noise| noise.sea_level());
        let opener = self.opener(name, noise);
        self.game.set_openable(name, noise_sea_level, opener);
        // What is forced there stays loaded with nobody in it: it is opened for that.
        if super::forces_chunks(&self.dir, name) {
            self.game.reach_dimension(name);
        }
        let elsewhere = self.elsewhere.lock();
        elsewhere.unwrap_or_else(PoisonError::into_inner).push(name);
    }

    /// What the game asks before it opens the dimension `name`: its files and its threads,
    /// which wait in `prepared` for the server's next turn.
    fn opener(&self, name: &'static str, noise: Option<Arc<NoiseGenerator>>) -> Opener {
        let site = self.site();
        let prepared = Arc::clone(&self.prepared);
        #[cfg(test)]
        let flat = self.flat_nether.clone();
        Box::new(move || {
            #[cfg(test)]
            if let Some(flat) = &flat {
                let generator = crate::world::flat_generator(flat);
                return site.prepare(&prepared, name, generator, None);
            }
            let Some(noise) = noise.clone() else {
                log::error!("{name} cannot be opened: nothing makes its land");
                return None;
            };
            site.prepare(&prepared, name, noise.clone(), Some(noise))
        })
    }

    fn site(&self) -> Site {
        let (compression, sync) = self.writing;
        Site {
            dir: self.dir.clone(),
            disk: self.disk.clone(),
            compression,
            sync,
        }
    }

    /// Takes the files of the dimensions which the game opened since the last time.
    fn attach_dimensions(&mut self) {
        let prepared = std::mem::take(&mut *lock(&self.prepared));
        for files in prepared {
            self.attach(files);
        }
    }

    /// Takes the files of one dimension, by whichever way it was opened: `/locate` reads those
    /// of the nether too.
    fn attach(&mut self, mut files: Files) {
        // One opened after `save-off` holds what it is given too.
        files.saver.hold(!self.game.saves_world());
        if files.dimension == NETHER {
            let nether = self.nether_files.lock();
            *nether.unwrap_or_else(PoisonError::into_inner) = Some(files.source.clone());
        }
        self.dimensions.push(files);
    }

    /// [`Self::open_dimension`] for a dimension of noise, whose chunks are decorated as
    /// the overworld's are.
    #[cfg(test)]
    pub(super) fn open_noise_dimension(
        &mut self,
        name: &'static str,
        noise: Arc<NoiseGenerator>,
    ) -> io::Result<()> {
        self.open(name, noise.clone(), Some(noise))
    }

    #[cfg(test)]
    fn open(
        &mut self,
        name: &'static str,
        generator: impl Generator + 'static,
        noise: Option<Arc<NoiseGenerator>>,
    ) -> io::Result<()> {
        // The game may have opened it already, for a player to be there.
        self.game.open_dimension(name);
        if self.dimensions.iter().any(|files| files.dimension == name) {
            return Ok(());
        }
        let sea = noise.as_ref().map(|noise| noise.sea_level());
        let opened = self.site().files(name, generator, noise);
        match opened {
            Ok((files, Saved { border, tickets })) => {
                if let Some(data) = border {
                    self.game.in_dimension(name, |game| game.load_border(&data));
                }
                if let Some(data) = tickets {
                    self.game
                        .in_dimension(name, |game| game.load_chunk_tickets(&data));
                }
                // Or the dimension takes the flat world's, -63.
                if let Some(sea) = sea {
                    self.game
                        .in_dimension(name, |game| game.set_noise_terrain(sea));
                }
                self.attach(files);
            }
            Err(error) => {
                self.game.close_idle_dimension(name);
                return Err(error);
            }
        }
        Ok(())
    }

    /// Exchanges the files of the dimension in the fields with those of `files`, a full
    /// pattern keeping a new one from being forgotten.
    fn exchange(&mut self, files: &mut Files) {
        let Files {
            dimension: _,
            source,
            light,
            saver,
            entity_files,
        } = files;
        std::mem::swap(&mut self.source, source);
        std::mem::swap(&mut self.light, light);
        std::mem::swap(&mut self.saver, saver);
        std::mem::swap(&mut self.entity_files, entity_files);
    }

    /// Where the chunks of the dimension `name` come from, if it has files.
    pub(super) fn source_of(&mut self, name: &str) -> Option<Arc<Source>> {
        self.attach_dimensions();
        if self.game.dimension() == name {
            return Some(Arc::clone(&self.source));
        }
        let files = self.dimensions.iter().find(|files| files.dimension == name);
        files.map(|files| Arc::clone(&files.source))
    }

    /// Runs `run` for the overworld, then for each other dimension which is open, with its
    /// game and its files in the fields.
    pub(super) fn each_dimension(&mut self, mut run: impl FnMut(&mut Self)) {
        self.attach_dimensions();
        run(self);
        for at in 0..self.dimensions.len() {
            self.in_files(at, &mut run);
        }
    }

    /// Runs `run` with the dimension of `self.dimensions[at]` in the fields.
    fn in_files<T>(&mut self, at: usize, run: impl FnOnce(&mut Self) -> T) -> T {
        let mut files = self.dimensions.swap_remove(at);
        let name = files.dimension;
        let back = self.game.dimension();
        self.exchange(&mut files);
        self.game.turn_to(name);
        let result = run(self);
        self.game.turn_to(back);
        self.exchange(&mut files);
        // Where it was, so that the order stays vanilla's.
        self.dimensions.push(files);
        let last = self.dimensions.len() - 1;
        self.dimensions.swap(at, last);
        result
    }

    /// Saves and unloads the dimensions in which nothing is left: nobody, no ticket, no
    /// chunk, and everything written.
    pub(super) fn close_idle_dimensions(&mut self) {
        // `save-off` holds what the writers were given.
        if !self.game.saves_world() {
            return;
        }
        for at in (0..self.dimensions.len()).rev() {
            let idle = self.in_files(at, |players| players.game.is_idle() && players.settle());
            if idle {
                let files = self.dimensions.remove(at);
                self.close_files(files);
            }
        }
    }

    /// Whether the dimension in the fields, which holds nothing, can be closed: every writer
    /// says that nothing waits and that nothing was refused. Otherwise it is asked again
    /// later.
    fn settle(&mut self) -> bool {
        self.save_border();
        if !self.is_written() {
            return false;
        }
        // What the light thread still held of the chunks which left is written too.
        let arrived = self.light.drain();
        let applied = self.light.applied();
        self.take_light(arrived, applied);
        self.save_chunks();
        self.is_written()
    }

    /// The chunks (their points of interest with them), the entities and the border. The
    /// reads asked of the entity thread are waited for with its writes.
    fn is_written(&self) -> bool {
        self.saver.is_clear()
            && self.entity_files.is_clear()
            && self.storage.border_written(self.game.dimension())
    }

    /// The dimension holds nothing and all of it is written: its threads end.
    fn close_files(&mut self, files: Files) {
        let since = Instant::now();
        let name = files.dimension;
        self.game.close_idle_dimension(name);
        files.close();
        log::info!("{name} unloaded in {} ms", since.elapsed().as_millis());
    }
}

impl Files {
    /// In the order of a stop: the light, the chunk workers, then the writers.
    pub(super) fn close(self) {
        self.light.close();
        self.source.stop_generation();
        self.saver.close();
        self.entity_files.close();
    }
}
