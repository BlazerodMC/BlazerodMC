//! Where the chunks of the overworld come from, and the threads that fetch them: read from
//! the region files, or generated, always off the tick. A corrupt chunk's files are copied
//! before it is generated again. Changed chunks go back to the files through [`Saver`].

use crate::disk::Disk;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::atomic::{AtomicI64, AtomicUsize};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, RwLockReadGuard};
use std::thread::{self, JoinHandle};
use std::time::UNIX_EPOCH;

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_game::generation::{Generator, NoiseGenerator, Shape};
use blazerod_game::loaded_chunks::poi::Found;
use blazerod_game::loaded_chunks::{LoadedChunk, Loading};
use blazerod_nbt::{Compound, Tag, read_named};
use blazerod_world::ChunkPos;
use blazerod_world::Error;
use blazerod_world::light::ChunkLight;
use blazerod_world::poi;
use blazerod_world::region::RegionStorage;
use blazerod_world::save::WorldDir;
use blazerod_world::saved_chunk::{self, Dimension, SavedChunk};

use crate::storage::Written;
#[cfg(test)]
use crate::world::{HEIGHT, MIN_Y};

mod generate;
mod save;
#[cfg(test)]
pub(crate) mod vanilla_lines;
pub use generate::Generation;
pub use save::Saver;

/// What the chunks of a dimension of this shape are read and written with.
const fn dimension_of(shape: Shape) -> Dimension<'static> {
    Dimension {
        min_y: shape.min_y,
        height: shape.height,
        sky_light: shape.sky_light,
        biomes: &WORLDGEN_BIOME.registry,
    }
}

/// The overworld's, which the tests write their chunks with.
#[cfg(test)]
const DIMENSION: Dimension<'static> = dimension_of(Shape::OVERWORLD);

/// The changed chunks which are not on disk yet, with the game time to write in them and the
/// player files which go first.
type Unsaved = HashMap<ChunkPos, Entry>;
/// The chunk, the game time to write in it, the players' files to write before it, and
/// whether the generation handed it over.
type Entry = (Arc<LoadedChunk>, i64, Option<Written>, bool);

/// What a chunk of the overworld is made from.
pub struct Source {
    generator: Box<dyn Generator>,
    /// The heights and the sky of this dimension.
    dimension: Dimension<'static>,
    /// The `region` folder of the overworld.
    folder: PathBuf,
    /// Held while a corrupt file is copied: several threads may come upon it at once.
    copying: Mutex<()>,
    /// Never held during a disk access: the tick takes it.
    unsaved: Mutex<Unsaved>,
    /// The groups of `unsaved` to be written as one which the writer has not taken yet.
    /// Locked before `unsaved`.
    together: Mutex<Vec<HashSet<ChunkPos>>>,
    /// What the saved chunks which were read for their starts answered. A saved chunk
    /// keeps the starts it has, so an answer stays true; that of a chunk which is not saved
    /// is not kept.
    checked: Mutex<HashMap<ChunkPos, Compound>>,
    /// How many saved chunks were read for their starts.
    #[cfg(test)]
    checks: AtomicUsize,
    /// The most chunks written under one journal so far.
    #[cfg(test)]
    largest: AtomicUsize,
    /// The chunks whose making panics.
    #[cfg(test)]
    pub panics: Mutex<std::collections::HashSet<ChunkPos>>,
    /// The jobs the generation workers have taken.
    #[cfg(test)]
    pub jobs: AtomicUsize,
    #[cfg(test)]
    halted: AtomicBool,
    /// How many of `unsaved` the disk has refused, to be tried again.
    refused: AtomicUsize,
    /// Held shared while the region files are read, and alone while they are written: how
    /// many writes there were.
    written: RwLock<u64>,
    /// Asked when a chunk cannot be read or written (`reportChunkLoadFailure`, `…SaveFailure`).
    pub disk: Arc<Disk>,
    /// Who has the features run, in a noise world.
    generation: OnceLock<Generation>,
    /// The game time of the last save, for the chunks which generation saves.
    time: AtomicI64,
}

/// The most answers kept of saved chunks read for their starts.
const CHECKED: usize = 4096;

#[cfg(test)]
thread_local! {
    /// The chunks this thread has decoded and the bytes it has read for portals.
    static READ: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// The `structures` of a chunk, its starts by name alone.
fn starts_named(structures: Option<&Compound>) -> Compound {
    let mut starts = Compound::new();
    if let Some(Tag::Compound(held)) = structures.and_then(|held| held.get("starts")) {
        for (name, _) in held.iter() {
            starts.insert(name.clone(), Tag::Compound(Compound::new()));
        }
    }
    let mut named = Compound::new();
    named.insert("starts", Tag::Compound(starts));
    named
}

/// One thread's read access to the region files.
pub struct Reader {
    regions: RegionStorage,
    /// The `poi` files.
    poi: RegionStorage,
    /// The writes done when `regions` last opened its files.
    seen: u64,
    /// The readers which share the limit of open files with this one, itself included.
    readers: usize,
}

impl Source {
    pub fn new(dir: &WorldDir, generator: impl Generator + 'static) -> Result<Self, Error> {
        let disk = Arc::new(Disk::new(dir.root().to_owned()));
        Self::of_dimension(dir, "minecraft:overworld", generator, disk)
    }

    /// The chunks of this dimension, `disk` being the one of the world, whose warnings are
    /// sent once for every dimension.
    pub fn of_dimension(
        dir: &WorldDir,
        dimension: &str,
        generator: impl Generator + 'static,
        disk: Arc<Disk>,
    ) -> Result<Self, Error> {
        Ok(Self {
            dimension: dimension_of(generator.shape()),
            generator: Box::new(generator),
            folder: dir.dimension_dir(dimension)?.join("region"),
            copying: Mutex::new(()),
            unsaved: Mutex::default(),
            together: Mutex::default(),
            checked: Mutex::default(),
            #[cfg(test)]
            checks: AtomicUsize::default(),
            #[cfg(test)]
            largest: AtomicUsize::default(),
            refused: AtomicUsize::new(0),
            #[cfg(test)]
            panics: Mutex::default(),
            #[cfg(test)]
            jobs: AtomicUsize::new(0),
            #[cfg(test)]
            halted: AtomicBool::new(false),
            written: RwLock::new(0),
            disk,
            generation: OnceLock::new(),
            time: AtomicI64::new(0),
        })
    }

    /// Whether the dimension of these chunks has a sky to light them.
    pub fn has_sky(&self) -> bool {
        self.dimension.sky_light
    }

    /// Has the features of the chunks run by `noise`, its generator, from now on. Without
    /// a `writer` nothing is saved. [`Self::stop_generation`] is to be called.
    pub fn start_generation(
        self: &Arc<Self>,
        noise: Arc<NoiseGenerator>,
        writer: Option<save::Handle>,
    ) -> io::Result<()> {
        let processors = thread::available_parallelism().map_or(1, usize::from);
        let generation = Generation::start(noise, self, writer, worker_count(processors))?;
        // Only the first is kept.
        let _ = self.generation.set(generation);
        Ok(())
    }

    /// The server stops: no chunk is made or decorated from now on, and whoever waits
    /// for one is answered [`HALTED`]. What is under way is finished and saved.
    pub fn halt_generation(&self) {
        #[cfg(test)]
        self.halted.store(true, Ordering::SeqCst);
        if let Some(generation) = self.generation.get() {
            generation.halt();
        }
    }

    #[cfg(test)]
    pub fn is_halted(&self) -> bool {
        self.halted.load(Ordering::SeqCst)
    }

    pub fn stop_generation(&self) {
        if let Some(generation) = self.generation.get() {
            generation.stop();
        }
    }

    /// The chunk as a player may be given it: [`Self::load`], or once final when its
    /// features are run.
    ///
    /// The first is what is left once the thread is gone: only the search for a new
    /// player's place can still ask then, and it keeps no chunk and places nobody.
    pub fn ready(&self, reader: &mut Reader, pos: ChunkPos) -> Loading {
        let asked = self.generation.get().and_then(|g| g.ask(pos));
        asked.unwrap_or_else(|| self.load(reader, pos))
    }

    /// Its own access to the region files, for one thread.
    pub fn regions(&self) -> Reader {
        self.shared_regions(1)
    }

    /// The same for one of `readers` threads, which share the limit of open files.
    fn shared_regions(&self, readers: usize) -> Reader {
        Reader {
            regions: RegionStorage::read_only(&self.folder).one_of(readers),
            poi: RegionStorage::read_only(self.folder.with_file_name("poi")).one_of(readers),
            seen: 0,
            readers,
        }
    }

    fn unsaved(&self) -> MutexGuard<'_, Unsaved> {
        self.unsaved.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Without light: the light thread computes it.
    pub fn generate(&self, pos: ChunkPos) -> LoadedChunk {
        let (chunk, unfinished) = self.generator.generate(pos);
        let light = ChunkLight::absent(chunk.sections().len());
        LoadedChunk::generated(chunk, Arc::new(light), unfinished)
    }

    /// What the region file holds at `pos`, and whether it is damaged there.
    fn bytes(&self, reader: &mut Reader, pos: ChunkPos) -> (Result<Option<Vec<u8>>, Error>, bool) {
        // Only the disk access holds the writer back, not the decoding.
        let written = self.read_lock();
        self.reopen(reader, *written);
        let bytes = reader.regions.read(pos);
        (bytes, reader.regions.is_damaged(pos))
    }

    /// What `/locate` asks of the saved chunks, on its own thread.
    pub(crate) fn stored_structures(
        self: &Arc<Self>,
    ) -> impl Fn(ChunkPos) -> Option<Compound> + Send + use<> {
        let source = Arc::clone(self);
        let reader = RefCell::new(source.regions());
        move |at| source.saved_structures(&mut reader.borrow_mut(), at)
    }

    /// What `/locate poi` reads of the chunks which are not loaded, on its own thread.
    pub(crate) fn stored_points(
        self: &Arc<Self>,
    ) -> impl Fn(ChunkPos) -> Vec<Found> + Send + use<> {
        let source = Arc::clone(self);
        let reader = RefCell::new(source.regions());
        move |at| source.saved_points(&mut reader.borrow_mut(), at)
    }

    /// The portals of a chunk which is not loaded, for a search of one: those of the blocks of
    /// the chunk which waits to be written or is stored, whatever its `poi` file holds, else
    /// what that file records. Nothing is generated or written.
    pub(crate) fn saved_portals(
        self: &Arc<Self>,
    ) -> impl Fn(ChunkPos) -> Vec<Found> + Send + use<> {
        let source = Arc::clone(self);
        let reader = RefCell::new(source.regions());
        move |at| source.portals_of(&mut reader.borrow_mut(), at)
    }

    fn portals_of(&self, reader: &mut Reader, pos: ChunkPos) -> Vec<Found> {
        let portal = |(_, record): &Found| record.kind.name == "minecraft:nether_portal";
        let of = |chunk: &LoadedChunk| {
            let pois = chunk.pois();
            let found = pois.heights().flat_map(|y| pois.section(pos, y));
            found.filter(portal).collect()
        };
        if let Some((chunk, ..)) = self.unsaved().get(&pos) {
            return of(chunk);
        }
        // Records which are all marked valid spare the decoding of their chunk. A chunk
        // without any says nothing: it is read (`PoiManager.ensureLoadedAndValid`).
        let bytes = {
            let written = self.read_lock();
            self.reopen(reader, *written);
            reader.poi.read(pos)
        };
        let root = match bytes {
            Ok(Some(bytes)) => {
                #[cfg(test)]
                READ.with(|read| read.set((read.get().0, read.get().1 + bytes.len())));
                read_named(&bytes, u64::MAX).ok().map(|(root, _)| root)
            }
            Ok(None) | Err(_) => None,
        };
        if let Some(root) = root.filter(poi::all_valid) {
            let lowest = self.dimension.min_y >> 4;
            let heights = lowest..lowest + i32::from(self.dimension.height / 16);
            let recorded = poi::stored(&root, pos, heights);
            return recorded.filter(|found| portal(found)).collect();
        }
        let (bytes, _) = self.bytes(reader, pos);
        if let Ok(Some(bytes)) = bytes
            && let Ok(saved) = decode(&bytes, pos, &self.dimension)
            && saved.holds_terrain()
        {
            #[cfg(test)]
            READ.with(|read| read.set((read.get().0 + 1, read.get().1 + bytes.len())));
            let mut chunk = self.stored(saved);
            self.restore_pois(reader, &mut chunk);
            return of(&chunk);
        }
        // No chunk which can be read: what its file records all the same.
        let recorded = self.saved_points(reader, pos);
        recorded.into_iter().filter(|found| portal(found)).collect()
    }

    /// The points of interest of a chunk which waits to be written, or those of its `poi`
    /// file.
    fn saved_points(&self, reader: &mut Reader, pos: ChunkPos) -> Vec<Found> {
        if let Some((chunk, ..)) = self.unsaved().get(&pos) {
            let pois = chunk.pois();
            return pois.heights().flat_map(|y| pois.section(pos, y)).collect();
        }
        let lowest = self.dimension.min_y >> 4;
        let heights = lowest..lowest + i32::from(self.dimension.height / 16);
        self.poi_file(reader, pos)
            .map_or_else(Vec::new, |root| poi::stored(&root, pos, heights).collect())
    }

    /// The `poi` file of the chunk at `pos`, if it has one which can be read.
    fn poi_file(&self, reader: &mut Reader, pos: ChunkPos) -> Option<Compound> {
        let bytes = {
            let written = self.read_lock();
            self.reopen(reader, *written);
            reader.poi.read(pos)
        };
        // Vanilla reads them without a quota, as the chunks.
        match bytes.map(|bytes| bytes.map(|bytes| read_named(&bytes, u64::MAX))) {
            Ok(Some(Ok((root, _)))) => return Some(root),
            Ok(None) => {}
            Ok(Some(Err(error))) => {
                self.disk
                    .chunk_failed("load", "poi", pos, &format!("{error:?}"));
            }
            Err(error) => self.disk.chunk_failed("load", "poi", pos, &error),
        }
        None
    }

    /// The names of the starts of the chunk at `pos`, as its `structures`, if it is saved
    /// or waits to be: what was built in a world already is not asked from the seed. None
    /// for one which is new, or which cannot be read: that one is made again, with its
    /// starts.
    fn saved_structures(&self, reader: &mut Reader, pos: ChunkPos) -> Option<Compound> {
        if let Some((chunk, ..)) = self.unsaved().get(&pos) {
            return chunk.saved().map(|saved| starts_named(saved.structures()));
        }
        if let Some(held) = self.checked().get(&pos) {
            return Some(held.clone());
        }
        let bytes = self.bytes(reader, pos).0.ok()??;
        #[cfg(test)]
        self.checks.fetch_add(1, Ordering::SeqCst);
        // The rest of the chunk is not made into one.
        let (root, _) = read_named(&bytes, u64::MAX).ok()?;
        root.get("status")?;
        let structures = match root.get("structures") {
            Some(Tag::Compound(structures)) => Some(structures),
            _ => None,
        };
        let held = starts_named(structures);
        let mut checked = self.checked();
        // As `StructureCheck` empties its sets.
        if checked.len() >= CHECKED {
            checked.clear();
        }
        checked.insert(pos, held.clone());
        Some(held)
    }

    fn checked(&self) -> MutexGuard<'_, HashMap<ChunkPos, Compound>> {
        self.checked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// [`Self::generate`] beside what the world has already.
    fn generate_beside(&self, reader: &mut Reader, pos: ChunkPos) -> LoadedChunk {
        let reader = RefCell::new(reader);
        let stored = |at| self.saved_structures(&mut reader.borrow_mut(), at);
        let (chunk, unfinished) = self.generator.generate_beside(pos, &stored);
        let light = ChunkLight::absent(chunk.sections().len());
        LoadedChunk::generated(chunk, Arc::new(light), unfinished)
    }

    /// The region files do not change while it is held.
    fn read_lock(&self) -> RwLockReadGuard<'_, u64> {
        self.written.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// The chunk not written yet, the stored chunk, or a generated one when none is stored,
    /// when it has no terrain yet or when it is corrupt. An error means its file must be left
    /// alone, and the chunk is not to be replaced.
    pub fn load(&self, reader: &mut Reader, pos: ChunkPos) -> Loading {
        // Newer than the file, which may be being written.
        if let Some((chunk, ..)) = self.unsaved().get(&pos) {
            return Ok(chunk.clone());
        }
        let at = format!("[{}, {}]", pos.x, pos.z);
        let (bytes, damaged) = self.bytes(reader, pos);
        let read = bytes.and_then(|bytes| {
            bytes
                .map(|bytes| decode(&bytes, pos, &self.dimension))
                .transpose()
        });
        if let Ok(Some(saved)) = &read
            && let Some(stored) = saved.misplaced
        {
            self.disk.chunk_misplaced("chunk", stored, pos);
        }
        let why = match read {
            // Blocks are never generated over: the status and `retrogen` stay in the file,
            // for vanilla to go on from.
            Ok(Some(saved)) if saved.holds_terrain() => {
                let mut chunk = self.stored(saved);
                self.restore_pois(reader, &mut chunk);
                return Ok(Arc::new(chunk));
            }
            Ok(Some(saved)) => {
                let mut chunk = self.finished(reader, saved, pos);
                self.restore_pois(reader, &mut chunk);
                return Ok(Arc::new(chunk));
            }
            Ok(None) if damaged => "its region file is damaged".to_owned(),
            Ok(None) => return Ok(Arc::new(self.generate_beside(reader, pos))),
            Err(Error::Corrupt(why)) => {
                self.disk.chunk_failed("load", "chunk", pos, &why);
                why
            }
            Err(error) => {
                // Vanilla converts another version and reports nothing: no report here either,
                // which would be written again at each load.
                if matches!(error, Error::Unsupported(_)) {
                    self.disk.check();
                } else {
                    self.disk.chunk_failed("load", "chunk", pos, &error);
                }
                log::error!(
                    "Chunk {at} of {} cannot be loaded: {error}. It is left untouched, and is \
                     not sent to players.",
                    self.folder.display()
                );
                return Err(error.to_string().into());
            }
        };
        let copied = {
            let _still = self.read_lock();
            self.set_aside(pos)
        };
        match copied {
            Ok(()) => {
                log::error!(
                    "Chunk {at} of {} is corrupt ({why}): a copy of its files is kept beside \
                     them, and the chunk is generated again.",
                    self.folder.display()
                );
                // Written over it, as vanilla does: one copy is then enough.
                Ok(Arc::new(self.generate_beside(reader, pos).replacing()))
            }
            Err(error) => {
                log::error!(
                    "Chunk {at} of {} is corrupt ({why}) and no copy of its files could be \
                     made: {error}. It is not generated again.",
                    self.folder.display()
                );
                Err("it is corrupt and cannot be copied".into())
            }
        }
    }

    /// What is open remembers where the chunks were: not to be used once they were written.
    fn reopen(&self, reader: &mut Reader, written: u64) {
        if reader.seen != written {
            *reader = self.shared_regions(reader.readers);
            reader.seen = written;
        }
    }

    /// Gives `chunk`, made from what its file holds, what its `poi` file says: the claims,
    /// which the blocks do not tell. A file which cannot be read is left to the writer, and
    /// the chunk keeps what its blocks say.
    fn restore_pois(&self, reader: &mut Reader, chunk: &mut LoadedChunk) {
        if let Some(root) = self.poi_file(reader, chunk.chunk.pos()) {
            chunk.restore_pois(&root);
        }
    }

    /// A stored chunk without the terrain it needs gets ours, and keeps the rest of what
    /// its file holds.
    fn finished(&self, reader: &mut Reader, mut saved: SavedChunk, pos: ChunkPos) -> LoadedChunk {
        let reader = RefCell::new(reader);
        let stored = |at| self.saved_structures(&mut reader.borrow_mut(), at);
        let (chunk, unfinished) = self.generator.generate_beside(pos, &stored);
        let light = ChunkLight::absent(chunk.sections().len());
        saved.finish(chunk, light.clone(), unfinished.as_deref());
        LoadedChunk::stored(saved, Arc::new(light))
    }

    /// With the light of its file, which the light thread keeps or computes again.
    fn stored(&self, saved: SavedChunk) -> LoadedChunk {
        let light = Arc::new(saved.light.clone());
        LoadedChunk::stored(saved, light)
    }

    /// Copies the files that hold `pos`, once per version of each.
    fn set_aside(&self, pos: ChunkPos) -> io::Result<()> {
        self.copy(&format!("r.{}.{}.mca", pos.x >> 5, pos.z >> 5))?;
        self.set_external_aside(pos)
    }

    /// The `.mcc` of `pos`, if it has one.
    fn set_external_aside(&self, pos: ChunkPos) -> io::Result<()> {
        self.copy(&format!("c.{}.{}.mcc", pos.x, pos.z))
    }

    fn copy(&self, name: &str) -> io::Result<()> {
        let _copying = self.copying.lock().unwrap_or_else(PoisonError::into_inner);
        keep_a_copy(&self.folder.join(name))
    }
}

fn decode(bytes: &[u8], pos: ChunkPos, dimension: &Dimension) -> Result<SavedChunk, Error> {
    // Vanilla reads chunks without a quota.
    let (root, _) = read_named(bytes, u64::MAX)
        .map_err(|error| Error::Corrupt(format!("invalid NBT ({error:?})")))?;
    saved_chunk::read(&root, pos, dimension)
}

pub(crate) fn keep_a_copy(file: &Path) -> io::Result<()> {
    let modified = match fs::metadata(file) {
        Ok(metadata) if metadata.is_file() => metadata.modified()?,
        Ok(_) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let stamp = modified.duration_since(UNIX_EPOCH).unwrap_or_default();
    let mut base = file.as_os_str().to_owned();
    base.push(format!(".corrupted_{}", stamp.as_millis()));
    // The date alone does not tell two versions apart: a tool may have restored it.
    let mut copy = base.clone();
    let mut other = 1;
    while Path::new(&copy).try_exists()? {
        if fs::read(&copy)? == fs::read(file)? {
            return Ok(());
        }
        copy = base.clone();
        copy.push(format!("_{other}"));
        other += 1;
    }
    // Under another name until it is whole.
    let mut unfinished = copy.clone();
    unfinished.push(".tmp");
    let done = fs::copy(file, &unfinished).and_then(|_| fs::rename(&unfinished, &copy));
    if done.is_err() {
        // Half a copy on a full disk would only take room.
        let _ = fs::remove_file(&unfinished);
    }
    done
}

/// What the tick changed since its last message: chunks to fetch, each with the number of
/// its request, or to drop (`None`), and the chunks around which to start.
pub type Command = (Vec<(ChunkPos, Option<u64>)>, Option<Vec<ChunkPos>>);

/// What waits to be fetched, shared by the workers. The tick only sends messages.
struct Queue {
    commands: mpsc::Receiver<Command>,
    waiting: HashMap<ChunkPos, u64>,
    /// `waiting`, farthest first, once sorted.
    order: Vec<ChunkPos>,
    centers: Vec<ChunkPos>,
    sorted: bool,
}

impl Queue {
    fn new(commands: mpsc::Receiver<Command>) -> Self {
        Self {
            commands,
            waiting: HashMap::new(),
            order: Vec::new(),
            centers: Vec::new(),
            sorted: true,
        }
    }

    fn apply(&mut self, (changes, centers): Command) {
        for (pos, request) in changes {
            if let Some(request) = request {
                self.sorted &= self.waiting.insert(pos, request).is_some();
            } else {
                self.waiting.remove(&pos);
            }
        }
        if let Some(centers) = centers {
            self.sorted = false;
            self.centers = centers;
        }
    }

    /// The waiting chunk nearest to a center, in chunks, then by position.
    fn pop(&mut self) -> Option<(ChunkPos, u64)> {
        if !self.sorted {
            self.sorted = true;
            self.order.clear();
            self.order.extend(self.waiting.keys());
            let centers = &self.centers;
            self.order.sort_by_cached_key(|pos| {
                let distance = centers.iter().map(|center| {
                    let x = center.x.abs_diff(pos.x);
                    x.max(center.z.abs_diff(pos.z))
                });
                std::cmp::Reverse((distance.min().unwrap_or(u32::MAX), pos.x, pos.z))
            });
        }
        // What was dropped since the sort is still in `order`.
        while let Some(pos) = self.order.pop() {
            if let Some(request) = self.waiting.remove(&pos) {
                return Some((pos, request));
            }
        }
        None
    }

    /// The next chunk to fetch, waiting for one. `None` once the loader is closed, whatever
    /// is left.
    fn next(&mut self) -> Option<(ChunkPos, u64)> {
        loop {
            loop {
                match self.commands.try_recv() {
                    Ok(command) => self.apply(command),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return None,
                }
            }
            if let Some(pos) = self.pop() {
                return Some(pos);
            }
            let command = self.commands.recv().ok()?;
            self.apply(command);
        }
    }
}

/// Why a chunk which was still to be made is not given by a server which stops.
pub const HALTED: &str = "the server is stopping";

/// Half the processors, which leaves the rest to the tick, the light thread, the
/// connections and the machine; 12 at most: on the 20 threads this was measured on, 16
/// workers were barely faster than 12, and every chunk goes through the one light thread.
/// On Windows, `available_parallelism` does not see an affinity mask: a server held to a few
/// processors by one gets the workers of the whole machine, which share those.
fn worker_count(processors: usize) -> usize {
    (processors / 2).clamp(1, 12)
}

/// The tick's side of the workers. It never waits for them until it closes.
pub struct Loader {
    /// `false`: nobody takes them any more.
    commands: Box<dyn Fn(Command) -> bool + Send>,
    /// Whose generation answers, in place of `workers`.
    generated: Option<Arc<Source>>,
    arrived: mpsc::Receiver<(ChunkPos, u64, Loading)>,
    /// The number of the request each wanted chunk waits for: what answers an earlier one
    /// was read before the chunk was last unloaded, and is stale.
    wanted: HashMap<ChunkPos, u64>,
    requests: u64,
    centers: Vec<ChunkPos>,
    workers: Vec<JoinHandle<()>>,
}

impl Loader {
    /// A worker takes one chunk at a time, so no more work than [`worker_count`] chunks is
    /// ever committed. The calling thread is unparked at each chunk ready.
    pub fn start(source: &Arc<Source>) -> io::Result<Self> {
        let processors = thread::available_parallelism().map_or(1, usize::from);
        let (commands, received) = mpsc::channel();
        let (sender, arrived) = mpsc::channel();
        let queue = Arc::new(Mutex::new(Queue::new(received)));
        let owner = thread::current();
        if let Some(generation) = source.generation.get() {
            generation.serve(sender, owner);
            return Ok(Self {
                commands: Box::new(generation.commands()),
                generated: Some(source.clone()),
                arrived,
                wanted: HashMap::new(),
                requests: 0,
                centers: Vec::new(),
                workers: Vec::new(),
            });
        }
        let count = worker_count(processors);
        let workers = (1..=count)
            .map(|n| {
                let (queue, source, sender) = (queue.clone(), source.clone(), sender.clone());
                let owner = owner.clone();
                let work = move || {
                    let mut regions = source.shared_regions(count);
                    loop {
                        let next = queue.lock().unwrap_or_else(PoisonError::into_inner).next();
                        let Some((pos, request)) = next else { break };
                        let load = || source.load(&mut regions, pos);
                        let loading = catch_unwind(AssertUnwindSafe(load))
                            .unwrap_or_else(|_| Err("reading it failed".into()));
                        if sender.send((pos, request, loading)).is_err() {
                            break;
                        }
                        owner.unpark();
                    }
                };
                thread::Builder::new()
                    .name(format!("Chunk Worker #{n}"))
                    .spawn(work)
            })
            .collect::<io::Result<_>>()?;
        Ok(Self {
            commands: Box::new(move |command| commands.send(command).is_ok()),
            generated: None,
            arrived,
            wanted: HashMap::new(),
            requests: 0,
            centers: Vec::new(),
            workers,
        })
    }

    /// Without workers: the test reads what is asked and answers it, in the order it wants.
    #[cfg(test)]
    pub fn scripted() -> (
        Self,
        mpsc::Receiver<Command>,
        mpsc::Sender<(ChunkPos, u64, Loading)>,
    ) {
        let (commands, received) = mpsc::channel();
        let (answers, arrived) = mpsc::channel();
        let loader = Self {
            commands: Box::new(move |command| commands.send(command).is_ok()),
            generated: None,
            arrived,
            wanted: HashMap::new(),
            requests: 0,
            centers: Vec::new(),
            workers: Vec::new(),
        };
        (loader, received, answers)
    }

    /// Passes on what changed, `centers` being sorted.
    pub fn request(&mut self, changes: Vec<(ChunkPos, bool)>, centers: Vec<ChunkPos>) {
        let moved = centers != self.centers;
        if moved {
            self.centers.clone_from(&centers);
        }
        let changes: Vec<_> = changes
            .into_iter()
            .map(|(pos, wanted)| {
                if wanted {
                    self.requests += 1;
                    self.wanted.insert(pos, self.requests);
                } else {
                    self.wanted.remove(&pos);
                }
                (pos, wanted.then_some(self.requests))
            })
            .collect();
        if (moved || !changes.is_empty()) && !(self.commands)((changes, moved.then_some(centers))) {
            log::error!("Chunks cannot be loaded: the chunk workers are gone");
        }
    }

    /// What arrived since the last call.
    pub fn arrived(&mut self) -> impl Iterator<Item = (ChunkPos, Loading)> {
        let answers = self.arrived.try_iter();
        answers.filter_map(|(pos, request, loading)| {
            let current = self.wanted.get(&pos) == Some(&request);
            current.then(|| {
                self.wanted.remove(&pos);
                (pos, loading)
            })
        })
    }

    /// Returns once every worker is done with the chunk it has; the rest is given up.
    pub fn close(self) {
        drop(self.commands);
        if let Some(source) = self.generated {
            source.stop_generation();
        }
        for worker in self.workers {
            if worker.join().is_err() {
                log::error!("A chunk worker panicked");
            }
        }
    }
}

#[cfg(test)]
mod tests;
