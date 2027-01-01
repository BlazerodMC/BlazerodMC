//! The files and the threads of the dimensions beside the one in the fields of [`Players`],
//! which follow those of the game (`Game::swap_level`): a dimension is exchanged in for its
//! turn, both at once, and what is written for one serves for every one.

use std::io;
use std::sync::{Arc, PoisonError};
use std::time::Instant;

use blazerod_game::generation::{Generator, NoiseGenerator};

use super::Players;

const NETHER: &str = "minecraft:the_nether";

/// Lets the tests of the binary go to a Nether which is not whole: a debug build alone reads
/// it.
const TEST_NETHER: &str = "BLAZEROD_TEST_NETHER";

/// Whether players may go to a Nether whose land lacks `missing`: a chunk of it carries no
/// mark of that and is never finished later, so nobody makes one before nothing is missing.
pub(super) fn nether_is_open(missing: &[String]) -> bool {
    missing.is_empty() || cfg!(debug_assertions) && std::env::var_os(TEST_NETHER).is_some()
}

use crate::chunks::{Saver, Source};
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

    /// The nether can be opened from now on.
    pub(super) fn offer_nether(&mut self, noise_sea_level: Option<i32>) {
        self.game.set_openable(NETHER, noise_sea_level);
        let elsewhere = self.elsewhere.lock();
        elsewhere
            .unwrap_or_else(PoisonError::into_inner)
            .push(NETHER);
    }

    /// Gives their files to the dimensions which the game opened since the last time: a
    /// player went there, or enters there.
    fn attach_dimensions(&mut self) {
        for name in self.game.open_dimensions() {
            if self.dimensions.iter().any(|files| files.dimension == name) {
                continue;
            }
            if let Err(error) = self.attach(name) {
                log::error!("{name} cannot be opened: {error}");
            }
        }
    }

    fn attach(&mut self, name: &'static str) -> io::Result<()> {
        #[cfg(test)]
        if let Some(flat) = &self.flat_nether {
            let flat = crate::world::flat_generator(flat);
            return self.open_dimension(name, flat);
        }
        match &self.nether {
            Some(noise) => self.open_noise_dimension(name, noise.clone()),
            None => Ok(()),
        }
    }

    /// [`Self::open_dimension`] for a dimension of noise, whose chunks are decorated as
    /// the overworld's are.
    pub(super) fn open_noise_dimension(
        &mut self,
        name: &'static str,
        noise: Arc<NoiseGenerator>,
    ) -> io::Result<()> {
        self.open(name, noise.clone(), Some(noise))
    }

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
        let opened = self.files_of(name, generator, noise);
        match opened {
            Ok(files) => {
                // Or the dimension takes the flat world's, -63.
                if let Some(sea) = sea {
                    self.game
                        .in_dimension(name, |game| game.set_noise_terrain(sea));
                }
                if name == NETHER {
                    let nether = self.nether_files.lock();
                    *nether.unwrap_or_else(PoisonError::into_inner) = Some(files.source.clone());
                }
                self.dimensions.push(files);
            }
            Err(error) => {
                self.game.close_idle_dimension(name);
                return Err(error);
            }
        }
        Ok(())
    }

    fn files_of(
        &mut self,
        name: &'static str,
        generator: impl Generator + 'static,
        noise: Option<Arc<NoiseGenerator>>,
    ) -> io::Result<Files> {
        let disk = self.disk.clone();
        let source = Source::of_dimension(&self.dir, name, generator, disk.clone());
        let source = Arc::new(source.map_err(io::Error::other)?);
        let folder = self.dir.dimension_dir(name).map_err(io::Error::other)?;
        let (compression, sync) = self.writing;
        let dir = self.dir.clone();
        let loaded = self.game.in_dimension(name, |game| {
            super::load_world_state(
                &dir,
                Some(name),
                crate::storage::WORLD_BORDER,
                "The border settings",
                |data| game.load_border(data),
            )
        });
        loaded.unwrap_or(Ok(()))?;
        let saver = Saver::start(&source, compression, sync)?;
        // Before the light thread, which asks the generation for its chunks.
        if let Some(noise) = noise {
            source.start_generation(noise, Some(saver.handle()))?;
        }
        Ok(Files {
            dimension: name,
            light: Light::start(&source)?,
            saver,
            entity_files: EntityFiles::start(folder.join("entities"), compression, sync, disk)?,
            source,
        })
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
