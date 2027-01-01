//! The chunks in memory: those the tickets request. This module does not produce them, it says
//! which ones it wants ([`LoadedChunks::take_requests`]) and receives what is ready.

use blazerod_worldgen::random::LegacyRandom;
use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use blazerod_data::{Block, BlockState, ChunkStatus, Fluid};
use blazerod_nbt::Compound;
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::light::{ChangedSections, ChunkLight};
use blazerod_world::poi::ChunkPois;
use blazerod_world::saved_chunk::SavedChunk;
use blazerod_world::saved_chunk::Unfinished;
use blazerod_world::saved_chunk::bee_nest;
use blazerod_world::ticks::{LevelTicks, NORMAL_PRIORITY, SavedTick, Tick};

use crate::block::Direction;
use crate::block::copper;
use crate::chunk_levels::{FULL_LEVEL, PosMap};
use crate::chunk_tickets::{ChunkLevels, LevelChange};
use crate::fluid::{FluidEffect, FluidRules};
use crate::map::draw::Surface;
use crate::sign::{self, Sign};
use crate::world_change::Chain;

mod bookshelves;
mod brushables;
pub(crate) use brushables::{Stroke, brushable, take_out};
mod comparators;
mod containers;
mod detectors;
mod jukeboxes;
mod lecterns;
mod pistons;
pub mod poi;
pub(crate) mod spawners;
mod workers;

pub(crate) use containers::News;
pub(crate) use containers::chunk_of;
pub(crate) use jukeboxes::{STOP as STOP_MUSIC, keep_song, song_of};
pub(crate) use lecterns::{page, page_count};
pub(crate) use pistons::Moving;

/// Between two handovers to writing of the same chunk, outside a full save
/// (`ChunkMap.saveChunkIfNeeded`).
const SAVE_DELAY: Duration = Duration::from_secs(10);

/// How long a chunk to be written waits for its light before its blocks are written without it.
/// Vanilla never waits (`ChunkMap.saveChunkIfNeeded` does not look at the light): its changed
/// chunk is written on the next tick, then at most [`SAVE_DELAY`] apart. The light normally comes
/// back within a tick or two, so a second is far more than it takes, and little next to
/// [`SAVE_DELAY`].
const LIGHT_WAIT: Duration = Duration::from_secs(1);

/// The most block ticks one game tick runs (`ServerLevel.tick`).
const MAX_TICKS: usize = 65_536;

/// A chunk shared among those who see it.
#[derive(Debug)]
pub struct LoadedChunk {
    pub chunk: Chunk,
    pub light: Arc<ChunkLight>,
    /// The compressed frame of its packet (#272): built outside the tick by the first one that
    /// sends it, then shared. Whoever modifies the chunk must clear it.
    pub frame: OnceLock<Box<[u8]>>,
    /// What maps see of the chunk.
    pub(crate) surface: Surface,
    /// What the chunk file contains, with the same blocks as `chunk`. `None`: a generated chunk
    /// that nothing has changed yet.
    saved: Option<Box<SavedChunk>>,
    /// Its points of interest, as its blocks and its `poi` file say.
    pois: ChunkPois,
    /// What a generated chunk which stopped at `terrain` is saved with, once it changes.
    unfinished: Option<Arc<Unfinished>>,
    /// What is in memory is not on disk (`ChunkAccess.isUnsaved`).
    unsaved: AtomicBool,
    /// The ticks lived in here which `saved` does not count yet. Beside the chunk, so that
    /// counting one does not copy a chunk which its writer holds.
    lived: AtomicI64,
    /// The last game time counted: two players near make no two ticks of one.
    lived_at: AtomicI64,
}

impl LoadedChunk {
    #[must_use]
    pub fn new(chunk: Chunk, light: Arc<ChunkLight>) -> Self {
        Self {
            pois: ChunkPois::scan(&chunk),
            chunk,
            light,
            frame: OnceLock::new(),
            surface: Surface::default(),
            saved: None,
            unfinished: None,
            unsaved: AtomicBool::new(false),
            lived: AtomicI64::new(0),
            lived_at: AtomicI64::new(i64::MIN),
        }
    }

    /// [`Self::new`] for a generated chunk which is not finished.
    #[must_use]
    pub fn generated(
        chunk: Chunk,
        light: Arc<ChunkLight>,
        unfinished: Option<Arc<Unfinished>>,
    ) -> Self {
        Self {
            unfinished,
            ..Self::new(chunk, light)
        }
    }

    /// A chunk that keeps what its file contains besides blocks and light, `light` being the one to
    /// send.
    #[must_use]
    pub fn stored(saved: SavedChunk, light: Arc<ChunkLight>) -> Self {
        let mut loaded = Self::new(saved.chunk().clone(), light);
        loaded.saved = Some(Box::new(saved));
        loaded
    }

    /// This chunk replaces on disk what cannot be read there: it must be written, otherwise the
    /// file would be found corrupted, and copied, at every load.
    #[must_use]
    pub fn replacing(mut self) -> Self {
        self.saved_mut();
        *self.unsaved.get_mut() = true;
        self
    }

    #[must_use]
    pub fn pois(&self) -> &ChunkPois {
        &self.pois
    }

    /// Changes the claims of one of its points of interest: it is then to be written.
    fn change_claim(&mut self, at: [i32; 3], change: fn(&mut ChunkPois, [i32; 3]) -> bool) -> bool {
        let changed = change(&mut self.pois, at);
        if changed {
            self.saved_mut();
            *self.unsaved.get_mut() = true;
        }
        changed
    }

    /// Takes what its `poi` file says. A section which was to be read again has the chunk
    /// written, for the file to be right without waiting for a change.
    pub fn restore_pois(&mut self, root: &Compound) {
        if self.pois.restore(&self.chunk, root) {
            self.saved_mut();
            *self.unsaved.get_mut() = true;
        }
    }

    pub(crate) fn saved_mut(&mut self) -> &mut SavedChunk {
        self.saved.get_or_insert_with(|| {
            let (chunk, light) = (self.chunk.clone(), (*self.light).clone());
            let mut saved = match &self.unfinished {
                Some(unfinished) => SavedChunk::unfinished(chunk, light, unfinished),
                None => SavedChunk::new(chunk, light),
            };
            // Whether it is right is only known when it is written ([`settle`]).
            saved.light_correct = false;
            Box::new(saved)
        })
    }

    /// Has the file say nothing of the light any more, so that it is computed when read back.
    /// `false` if it already says nothing, or if there is no file.
    pub fn unlight(&mut self) -> bool {
        let saved = self.saved.as_mut().filter(|saved| saved.light_is_correct());
        let Some(saved) = saved else {
            return false;
        };
        saved.drop_light();
        *self.unsaved.get_mut() = true;
        true
    }

    /// Places a block and returns the old one, or `None` if nothing changes. The only way to change
    /// blocks without losing the change.
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, state: BlockState) -> Option<BlockState> {
        // The file and the sent chunk undergo the same change.
        self.saved_mut().set_block(x, y, z, state)?;
        let old = self.chunk.set_block(x, y, z, state)?;
        let pos = self.chunk.pos();
        let at = [pos.x * 16 + (x & 15), y, pos.z * 16 + (z & 15)];
        self.pois.block_changed(at, old, state);
        self.frame = OnceLock::new();
        self.surface.forget(x, z);
        *self.unsaved.get_mut() = true;
        Some(old)
    }

    /// What a generated chunk which has not been saved yet would be saved with.
    #[must_use]
    pub fn unfinished(&self) -> Option<&Unfinished> {
        self.unfinished.as_deref()
    }

    /// What must be written, present as soon as the chunk needs writing.
    #[must_use]
    pub fn saved(&self) -> Option<&SavedChunk> {
        self.saved.as_deref()
    }

    /// The structures which start in the chunk and those which reach it.
    pub(crate) fn structures(&self) -> Option<&Compound> {
        match &self.saved {
            Some(saved) => saved.structures(),
            None => self.unfinished().map(|unfinished| &unfinished.structures),
        }
    }

    /// `incrementInhabitedTime`, once for the game time `now`. It has nothing written by
    /// itself, as in vanilla.
    pub(crate) fn live(&self, now: i64) {
        if self.lived_at.swap(now, Ordering::Relaxed) != now {
            self.lived.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// `getInhabitedTime`.
    #[must_use]
    pub fn inhabited_time(&self) -> i64 {
        let saved = self.saved().map_or(0, |saved| saved.inhabited_time);
        saved.saturating_add(self.lived.load(Ordering::Relaxed))
    }

    #[must_use]
    pub fn is_unsaved(&self) -> bool {
        self.unsaved.load(Ordering::Acquire)
    }

    /// Whether blocks of it await the updates of a chunk which has just been finished.
    fn awaits_post_processing(&self) -> bool {
        match (&self.saved, &self.unfinished) {
            (Some(saved), _) => saved.awaits_post_processing(),
            (None, Some(unfinished)) => unfinished.post_processing.iter().any(|l| !l.is_empty()),
            (None, None) => false,
        }
    }

    /// This chunk, as it is, is on disk.
    pub fn mark_saved(&self) {
        self.unsaved.store(false, Ordering::Release);
    }
}

/// The copy that is modified while another thread reads the original.
impl Clone for LoadedChunk {
    fn clone(&self) -> Self {
        Self {
            chunk: self.chunk.clone(),
            light: self.light.clone(),
            frame: OnceLock::new(),
            surface: self.surface.clone(),
            saved: self.saved.clone(),
            pois: self.pois.clone(),
            unfinished: self.unfinished.clone(),
            unsaved: AtomicBool::new(self.is_unsaved()),
            lived: AtomicI64::new(self.lived.load(Ordering::Relaxed)),
            lived_at: AtomicI64::new(self.lived_at.load(Ordering::Relaxed)),
        }
    }
}

/// Has the chunk written again. One which is shared is copied, as for a block: the writer which
/// holds it marks its own version saved, and not what has changed since.
fn touch(chunk: &mut Arc<LoadedChunk>) {
    *Arc::make_mut(chunk).unsaved.get_mut() = true;
}

/// Puts in what is to be written the ticks lived in the chunk since.
fn count_lived(chunk: &mut Arc<LoadedChunk>) {
    if chunk.saved.is_none() || chunk.lived.load(Ordering::Relaxed) == 0 {
        return;
    }
    let chunk = Arc::make_mut(chunk);
    let lived = std::mem::take(chunk.lived.get_mut());
    let saved = chunk.saved_mut();
    saved.inhabited_time = saved.inhabited_time.saturating_add(lived);
}

/// Gives what is to be written the light of the chunk if it is `whole`, or takes it away if the
/// light may be `behind` the blocks around. A chunk that is not whole has no light to give: what
/// its file holds is kept only if it says the same as the latest light of the chunk.
fn settle(chunk: &mut Arc<LoadedChunk>, whole: bool, behind: bool) {
    let Some(saved) = chunk.saved() else {
        return;
    };
    if behind {
        if saved.light_is_correct() {
            Arc::make_mut(chunk).unlight();
        }
    } else if whole
        && saved.status >= ChunkStatus::FEATURES
        && !(saved.light_is_correct() && saved.has_levels_of(&chunk.light) && !saved.awaits_light())
    {
        let chunk = Arc::make_mut(chunk);
        if let Some(saved) = &mut chunk.saved {
            saved.set_light(&chunk.light);
        }
    } else if !whole
        // Not one that is as on disk: there is nothing to write.
        && chunk.is_unsaved()
        && saved.light_is_correct()
        && !saved.has_levels_of(&chunk.light)
    {
        Arc::make_mut(chunk).unlight();
    }
}

/// Gives what is to be written the ticks of the chunk, if it has some or its file says it has.
fn store_ticks(
    chunk: &mut Arc<LoadedChunk>,
    blocks: Arc<[SavedTick]>,
    fluids: Arc<[SavedTick<Fluid>]>,
) {
    let listed = chunk.saved();
    let blocks_kept = listed.map(SavedChunk::block_ticks);
    if blocks_kept.map_or(!blocks.is_empty(), |kept| *kept != blocks) {
        Arc::make_mut(chunk).saved_mut().set_block_ticks(blocks);
    }
    let fluids_kept = chunk.saved().map(SavedChunk::fluid_ticks);
    if fluids_kept.map_or(!fluids.is_empty(), |kept| *kept != fluids) {
        Arc::make_mut(chunk).saved_mut().set_fluid_ticks(fluids);
    }
}

/// Whether `at` and its 8 neighbours are there: what a chunk needs to tick. Unreadable ones count:
/// vanilla puts new chunks in their place.
fn surrounded(chunks: &PosMap<Option<(Loading, u64)>>, at: ChunkPos) -> bool {
    let around = (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z)));
    around.into_iter().all(|(x, z)| {
        let at = ChunkPos {
            x: at.x.saturating_add(x),
            z: at.z.saturating_add(z),
        };
        matches!(chunks.get(&at), Some(Some(_)))
    })
}

/// Whether a write in `pos` or around it is in `behind`: its light may reach `pos`.
fn is_behind(behind: &HashMap<ChunkPos, u64>, pos: ChunkPos) -> bool {
    let near = |x: i32, z: i32| ChunkPos {
        x: pos.x.saturating_add(x),
        z: pos.z.saturating_add(z),
    };
    !behind.is_empty() && (-1..=1).any(|x| (-1..=1).any(|z| behind.contains_key(&near(x, z))))
}

/// A ready chunk, or why it cannot be loaded without risk to its file.
pub type Loading = Result<Arc<LoadedChunk>, Arc<str>>;

/// A block which has left its cell to fall.
#[derive(Debug)]
pub(crate) struct Fallen {
    pub(crate) pos: [i32; 3],
    pub(crate) state: BlockState,
    /// For each block fallen and at most: a stalactite's tip hurts.
    pub(crate) hurts: Option<(f32, i32)>,
}

#[derive(Debug, Default)]
pub struct LoadedChunks {
    /// The requested chunks: `None` until they have arrived.
    chunks: PosMap<Option<(Loading, u64)>>,
    /// Since the last take, in order: to load (true) or to abandon.
    requests: Vec<(ChunkPos, bool)>,
    /// The number of chunks that have arrived, see [`LoadedChunks::stamp`].
    arrivals: u64,
    /// The chunks not to be sent yet: their neighbors are not all lit.
    held: HashSet<ChunkPos>,
    /// The chunks which arrived without their first animals, the oldest first; some may be
    /// gone since.
    unpopulated: VecDeque<ChunkPos>,
    /// The chunks released since the last take that still have to be written.
    unloaded: Vec<Arc<LoadedChunk>>,
    /// The chunks changed since their last handover to writing, in order
    /// (`ChunkMap.chunksToEagerlySave`), each one once.
    changed: Vec<ChunkPos>,
    queued: HashSet<ChunkPos>,
    /// Positions changed by [`LoadedChunks::change_block`] since the last take, with repeats,
    /// for those who watch them.
    pub(crate) block_changes: Vec<[i32; 3]>,
    /// Every block written since the last take, in order, for the light thread.
    written: Vec<([i32; 3], BlockState)>,
    /// The chunks whose light is that of all the world around: sendable, with no unreadable
    /// neighbor. It can be saved as correct.
    whole: HashSet<ChunkPos>,
    /// The chunks written whose light is not back yet, with the number of the batch of
    /// [`Self::take_written`] that carries the latest write.
    behind: HashMap<ChunkPos, u64>,
    /// Since when each chunk to be written has been found behind ([`LIGHT_WAIT`]).
    waiting: HashMap<ChunkPos, Instant>,
    /// How many batches [`Self::take_written`] gave.
    batches: u64,
    /// The loaded chunks whose light changed since the last take, for those who watch them.
    relit: HashMap<ChunkPos, ChangedSections>,
    /// The blocks it destroyed, with what they were.
    pub(crate) destroyed: Vec<([i32; 3], BlockState)>,
    /// The block which has just left its cell to fall, for the game to make its entity.
    pub(crate) fallen: Vec<Fallen>,
    /// Where TNT was lit, for the game to make the entities before those tick.
    pub(crate) primed: Vec<[i32; 3]>,
    /// What comparators read of item frames: by cell, those in it, each with its way and its
    /// signal. The game keeps it in step with its frames.
    framed: HashMap<[i32; 3], Vec<(i32, Direction, u8)>>,
    /// The game rule `tnt_explodes` is off: nothing lights TNT.
    pub(crate) tnt_inert: bool,
    /// The writer of the fire asks for its tick itself.
    pub(crate) fire_asks: bool,
    /// This dimension lights no Nether portal (`BaseFireBlock.inPortalDimension`).
    pub(crate) no_portals: bool,
    /// The block entities of the blocks which gave way to others, with the states those had:
    /// what they hold is still to be let out ([`crate::game::Game::spill_removed`]).
    pub(crate) removed_entities: Vec<([i32; 3], BlockState, Compound)>,
    /// Who may write on which sign (`playerWhoMayEdit`): a player's id, until the text is
    /// back, the player is too far or the block is another.
    pub(crate) sign_editors: HashMap<[i32; 3], i32>,
    /// The sea level while it rains, for what asks here where it does: set before the tick of
    /// a fire.
    pub(crate) raining_over: Option<i32>,
    /// Those which drop without the particles of a destroyed block: what a sponge tore up, and
    /// wire left without its support.
    pub(crate) soaked: Vec<([i32; 3], BlockState)>,
    /// The block and shape updates which wait ([`crate::world_change`]).
    pub(crate) chain: Chain,
    /// `max-chained-neighbor-updates`, `None` for its default.
    pub(crate) max_chained: Option<i32>,
    /// What an `updateShape` draws from (the level's generator in vanilla), 0 until seeded.
    pub(crate) shape_random: Option<LegacyRandom>,
    /// The containers whose items are held, by chunk ([`containers`]).
    containers: PosMap<containers::Held>,
    /// How many look into each ender chest looked into.
    ender_openers: HashMap<[i32; 3], i32>,
    /// The spawners, in the order they came ([`spawners`]).
    spawners: Vec<spawners::Placed>,
    /// The vaults and trial spawners; a vault with the game time it last refused what was put
    /// in it.
    workers: std::collections::BTreeMap<[i32; 3], i64>,
    /// The suspicious blocks being brushed ([`brushables`]).
    brushed: std::collections::BTreeMap<[i32; 3], brushables::Brushed>,
    /// The daylight detectors, in the order they came ([`detectors`]).
    detectors: Vec<[i32; 3]>,
    /// The chunks which hold a furnace or a brewing stand, in the order they came to: those
    /// which are ticked.
    tickers: Vec<ChunkPos>,
    /// The scheduled block ticks of the loaded chunks.
    pub(crate) ticks: LevelTicks,
    /// The block ticks of this game tick which have not run yet.
    pub(crate) due_now: HashSet<([i32; 3], Block)>,
    /// The game time of the latest [`Self::due_ticks`].
    pub(crate) tick_time: i64,
    /// Where and when the redstone torches went out lately (`RECENT_TOGGLES`), oldest first.
    pub(crate) torch_toggles: VecDeque<([i32; 3], i64)>,
    /// The same for the fluids.
    pub(crate) fluid_ticks: LevelTicks<Fluid>,
    /// The game rules and the dimension's attribute fluids follow.
    pub(crate) fluid_rules: FluidRules,
    /// The type of the dimension has no `has_skylight`: it has no light of the sky, and what
    /// asks for it reads none (`LevelLightEngine` without a `skyEngine`).
    pub(crate) no_sky: bool,
    /// The level events of blocks as they were written: where, which and their data.
    pub(crate) level_events: Vec<([i32; 3], i32, i32)>,
    /// The sounds blocks make on their own, to be told: where, and the sound event.
    pub(crate) sounds: Vec<([i32; 3], i32)>,
    /// What the containers which are not held were last read to give, by chunk, forgotten
    /// with their entry or their chunk.
    pub(crate) read_signals: HashMap<ChunkPos, HashMap<[i32; 3], Option<u8>>>,
    /// The containers with a loot table which a comparator has read, for the game to draw.
    pub(crate) compared_loot: BTreeSet<[i32; 3]>,
    /// The moving pistons ([`pistons`]).
    movers: pistons::Movers,
    /// The events the pistons ask for: where, the block, the event and its direction.
    pub(crate) asked_events: Vec<([i32; 3], Block, u8, u8)>,
    /// The bells which have been rung, to be heard.
    pub(crate) rings: Vec<[i32; 3]>,
    /// The tripwire hooks which were heard: where, the sound event and its pitch.
    pub(crate) hook_sounds: Vec<([i32; 3], i32, f32)>,
    /// The big dripleaves which were heard going down (`true`) or coming back.
    pub(crate) tilts: Vec<([i32; 3], bool)>,
    /// The game time, set by the tick.
    pub(crate) time: i64,
    /// Whether the scheduled ticks, random ticks or block events of a tick are running
    /// (`ServerLevel.isHandlingTick`).
    pub(crate) handling_tick: bool,
    /// The edges of the world border, `None` for no limit: west, north, east, south.
    pub(crate) border: Option<[f64; 4]>,
    /// The signals the comparators of each chunk were left giving.
    comparators: HashMap<ChunkPos, comparators::Comparators>,
    /// What a fluid has done that players see or hear.
    pub(crate) fluid_effects: Vec<([i32; 3], FluidEffect)>,
    /// What the block entities of the destroyed blocks held, for their drops.
    pub(crate) washed_entities: Vec<([i32; 3], Compound)>,
    /// The chunks which hold marks to post-process, in the order they arrived.
    unprocessed: Vec<ChunkPos>,
    /// Those handed over recently, and when they can be handed over again
    /// (`ChunkMap.nextChunkSaveTime`).
    delayed: HashMap<ChunkPos, Instant>,
}

impl LoadedChunks {
    /// The frame `id` of `cell` shows `shown` from now on; `None` once it is gone.
    pub(crate) fn set_framed(&mut self, id: i32, cell: [i32; 3], shown: Option<(Direction, u8)>) {
        let frames = self.framed.entry(cell).or_default();
        frames.retain(|frame| frame.0 != id);
        frames.extend(shown.map(|(facing, signal)| (id, facing, signal)));
        if frames.is_empty() {
            self.framed.remove(&cell);
        }
    }

    /// `getItemFrame`: the signal of the one frame of `cell` which looks `facing`, none with
    /// more than one.
    pub(crate) fn frame_signal(&self, cell: [i32; 3], facing: Direction) -> Option<u8> {
        let mut looking = self.framed.get(&cell)?.iter().filter(|f| f.1 == facing);
        let first = looking.next()?;
        looking.next().is_none().then_some(first.2)
    }

    /// Requests `pos`, or releases it. A chunk released then requested again is loaded anew.
    pub fn want(&mut self, pos: ChunkPos, wanted: bool) {
        if !wanted {
            self.sync_containers(pos);
            self.sync_spawners(pos);
            self.forget_spawners(pos);
            self.forget_workers(pos);
            self.forget_detectors(pos);
            self.forget_brushed_of(pos);
            self.read_signals.remove(&pos);
            self.sync_movers(pos);
            self.movers.forget(pos);
            self.comparators.remove(&pos);
            if self.containers.remove(&pos).is_some() {
                self.tickers.retain(|&chunk| chunk != pos);
            }
        }
        match self.chunks.entry(pos) {
            Entry::Vacant(entry) if wanted => {
                entry.insert(None);
                self.requests.push((pos, true));
            }
            Entry::Occupied(entry) if !wanted => {
                self.unprocessed.retain(|&at| at != pos);
                self.delayed.remove(&pos);
                self.waiting.remove(&pos);
                self.held.remove(&pos);
                let whole = self.whole.remove(&pos);
                // Said even of an arrived chunk: the light thread holds it until then.
                self.requests.push((pos, false));
                let blocks = self.ticks.unload(pos);
                let fluids = self.fluid_ticks.unload(pos);
                if let Some((Ok(mut chunk), _)) = entry.remove() {
                    store_ticks(&mut chunk, blocks, fluids);
                    if chunk.saved.is_none() {
                        return;
                    }
                    count_lived(&mut chunk);
                    settle(&mut chunk, whole, is_behind(&self.behind, pos));
                    self.unloaded.push(chunk);
                }
            }
            _ => {}
        }
    }

    /// Requests or releases what the changed levels call for, in their order.
    pub fn follow(&mut self, changes: &[LevelChange]) {
        // Levels beyond this only require partial generation. Most changes do not cross this limit:
        // the table is not consulted.
        let wants = |levels: ChunkLevels| levels.loading <= FULL_LEVEL;
        for change in changes {
            if wants(change.old) != wants(change.new) {
                self.want(change.pos, wants(change.new));
            }
        }
    }

    /// What has been requested since the last call.
    pub fn take_requests(&mut self) -> Vec<(ChunkPos, bool)> {
        std::mem::take(&mut self.requests)
    }

    /// The chunks released since the last call which are no longer as generated, read from disk
    /// or changed: the caller writes the unsaved ones, keeping them until they are on disk, and
    /// gives them all to whoever holds an older copy.
    pub fn take_unloaded(&mut self) -> Vec<Arc<LoadedChunk>> {
        std::mem::take(&mut self.unloaded)
    }

    /// The changed chunks to write now, at most `max`: they stay loaded, and a handed-over chunk is
    /// not handed over again before [`SAVE_DELAY`] and a new change.
    pub fn take_due(&mut self, now: Instant, max: usize) -> Vec<Arc<LoadedChunk>> {
        self.take_to_write(now, max, false)
    }

    /// A chunk whose light is behind waits for it, [`LIGHT_WAIT`] at most and not at all with
    /// `all`: it is then written without light, and again once the light is there.
    fn take_to_write(&mut self, now: Instant, max: usize, all: bool) -> Vec<Arc<LoadedChunk>> {
        let mut due = Vec::new();
        self.changed.retain(|&pos| {
            // Once full, the rest is not even looked at, as in vanilla.
            // A chunk in its delay costs nothing more: it may be most of the list.
            if due.len() >= max || self.delayed.get(&pos).is_some_and(|&next| now < next) {
                return true;
            }
            let behind = is_behind(&self.behind, pos);
            if behind {
                let since = *self.waiting.entry(pos).or_insert(now);
                if !all && now.saturating_duration_since(since) < LIGHT_WAIT {
                    return true;
                }
            }
            // The next wait starts anew.
            self.waiting.remove(&pos);
            if let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&pos)
                && chunk.is_unsaved()
            {
                if let Some(held) = self.containers.get_mut(&pos) {
                    containers::store(held, chunk);
                }
                spawners::store(&mut self.spawners, pos, chunk);
                if let Some(held) = self.comparators.get_mut(&pos) {
                    comparators::store(held, chunk);
                }
                pistons::store(&self.movers, pos, chunk);
                count_lived(chunk);
                self.delayed.insert(pos, now + SAVE_DELAY);
                if behind {
                    // Its next wait is part of the delay: still ten seconds between two writes.
                    self.delayed.insert(pos, now + SAVE_DELAY - LIGHT_WAIT);
                    // A copy: the chunk itself stays to be written.
                    let mut unlit = Arc::new((**chunk).clone());
                    store_ticks(
                        &mut unlit,
                        self.ticks.saved(pos),
                        self.fluid_ticks.saved(pos),
                    );
                    settle(&mut unlit, false, true);
                    due.push(unlit);
                    return true;
                }
                store_ticks(chunk, self.ticks.saved(pos), self.fluid_ticks.saved(pos));
                settle(chunk, self.whole.contains(&pos), false);
                due.push(chunk.clone());
            }
            self.queued.remove(&pos);
            false
        });
        due
    }

    /// All changed chunks, for a full save, which waits for no delay.
    pub fn take_changed(&mut self, now: Instant) -> Vec<Arc<LoadedChunk>> {
        self.delayed.clear();
        self.take_to_write(now, usize::MAX, true)
    }

    /// Has written again the chunks whose file says that their light is right while it is behind,
    /// around those which changed too: without light by the next take, then with it.
    pub fn change_lit_behind(&mut self) {
        for (&pos, slot) in &mut self.chunks {
            if let Some((Ok(chunk), _)) = slot
                && chunk.saved().is_some_and(SavedChunk::light_is_correct)
                && is_behind(&self.behind, pos)
            {
                touch(chunk);
                if self.queued.insert(pos) {
                    self.changed.push(pos);
                }
            }
        }
    }

    fn mark_changed(&mut self, pos: ChunkPos) {
        if self.queued.insert(pos) {
            self.changed.push(pos);
        }
    }

    /// Releases all chunks, on shutdown.
    pub fn unload_all(&mut self) {
        let all: Vec<_> = self.chunks.keys().copied().collect();
        for pos in all {
            self.want(pos, false);
        }
    }

    /// Gives a loaded chunk the structures a test wants it to have.
    #[cfg(test)]
    pub(crate) fn set_structures(&mut self, pos: ChunkPos, structures: Compound) {
        let held = self.chunks.get_mut(&pos).and_then(Option::as_mut);
        let loaded = held.and_then(|held| held.0.as_mut().ok()).expect("loaded");
        Arc::make_mut(loaded).saved_mut().set_structures(structures);
    }

    /// Whether the column at `x`, `z` is within the world border.
    pub(crate) fn within_border(&self, x: i32, z: i32) -> bool {
        self.border.is_none_or(|[west, north, east, south]| {
            let (x, z) = (f64::from(x), f64::from(z));
            x >= west && x < east && z >= north && z < south
        })
    }

    /// [`LoadedChunk::set_block`] on the chunk loaded at `pos`, `x` and `z` taken within the chunk.
    pub fn set_block(
        &mut self,
        pos: ChunkPos,
        (x, y, z): (i32, i32, i32),
        state: BlockState,
    ) -> Option<BlockState> {
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&pos) else {
            return None;
        };
        // Without effect, the chunk is not copied.
        let above = y - chunk.chunk.min_y();
        let outside =
            usize::try_from(above).map_or(true, |above| above >= chunk.chunk.sections().len() * 16);
        if outside || chunk.chunk.block(x, y, z) == state {
            return None;
        }
        let at = [pos.x * 16 + (x & 15), y, pos.z * 16 + (z & 15)];
        let before = chunk.chunk.block(x, y, z);
        let replaced = before.block() != state.block();
        // The block entity, and how many look into it, stay from one copper chest or statue
        // to another.
        let replaced = replaced && !copper::keeps_entity(before.block(), state.block());
        let mut removed = None;
        if replaced {
            self.forget_container(at);
            if before.block() == Block::SPAWNER {
                self.forget_spawner(at);
            }
            if workers::works(before.block()) {
                self.forget_worker(at);
            }
            if before.block() == Block::DAYLIGHT_DETECTOR {
                self.forget_detector(at);
            }
            self.forget_comparator(at);
            if brushables::brushable(before.block()) {
                self.forget_brushed(at);
            }
            if before.block() == Block::MOVING_PISTON {
                self.movers.take(at);
            }
            // `BlockEntity.preRemoveSideEffects`: every removal passes here.
            if before.block_entity() {
                removed = self.block_entity(at).cloned();
            }
        }
        let Some(Some((Ok(chunk), stamp))) = self.chunks.get_mut(&pos) else {
            return None;
        };
        let old = Arc::make_mut(chunk).set_block(x, y, z, state)?;
        self.arrivals += 1;
        *stamp = self.arrivals;
        if let Some(entity) = removed {
            self.removed_entities.push((at, before, entity));
        }
        if replaced {
            self.sign_editors.remove(&at);
            self.create_block_entity(at, state.block());
            if state.block() == Block::COMPARATOR {
                self.create_comparator(at);
            }
        }
        self.mark_changed(pos);
        self.written.push((at, state));
        self.behind.insert(pos, self.batches + 1);
        Some(old)
    }

    /// The next `most` marks of the chunks which `ticks`, their 8 neighbours being there:
    /// those of the chunk at the least `distance` first, at the same one of the chunk which
    /// came first. A chunk left with marks runs none of its ticks until they are done, as
    /// vanilla starts to tick a chunk only after all of its own.
    pub(crate) fn take_post_processing(
        &mut self,
        ticks: impl Fn(ChunkPos) -> bool,
        distance: impl Fn(ChunkPos) -> i64,
        most: usize,
    ) -> Vec<[i32; 3]> {
        let waiting = self.unprocessed.iter().copied();
        let mut due: Vec<ChunkPos> = waiting
            .filter(|&pos| ticks(pos) && surrounded(&self.chunks, pos))
            .collect();
        due.sort_by_cached_key(|&pos| distance(pos));
        let mut marks = Vec::new();
        let mut done = HashSet::new();
        for pos in due {
            if marks.len() >= most {
                break;
            }
            if let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&pos) {
                let chunk = Arc::make_mut(chunk);
                let saved = chunk.saved_mut();
                marks.extend(saved.take_post_processing(most - marks.len()));
                if !saved.awaits_post_processing() {
                    done.insert(pos);
                }
                *chunk.unsaved.get_mut() = true;
                self.mark_changed(pos);
            }
        }
        self.unprocessed.retain(|pos| !done.contains(pos));
        marks
    }

    /// The file of `pos` is to be written again for its ticks.
    fn ticks_changed(&mut self, pos: ChunkPos) {
        if let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&pos) {
            touch(chunk);
            self.mark_changed(pos);
        }
    }

    /// `scheduleTick`: has `block` at `pos` tick in `delay` game ticks. Nothing where no chunk is
    /// loaded, or if it already waits for one.
    pub fn schedule_tick(&mut self, pos: [i32; 3], block: Block, delay: i32, priority: i8) {
        let at = ChunkPos {
            x: pos[0] >> 4,
            z: pos[2] >> 4,
        };
        if self.get(at).is_some() && self.ticks.schedule(at, pos, block, delay, priority) {
            self.ticks_changed(at);
        }
    }

    /// Whether `block` at `pos` already waits for its tick.
    pub(crate) fn awaits_tick(&self, pos: [i32; 3], block: Block) -> bool {
        let at = ChunkPos {
            x: pos[0] >> 4,
            z: pos[2] >> 4,
        };
        self.ticks.waits(at, pos, block)
    }

    /// Takes out the block ticks due at `now` in the chunks which `ticking`, in the order to run
    /// them, each with its chunk. The ticks of the file of a chunk which `starting` for the first
    /// time, its 8 neighbours being there (`prepareTickingChunk`), count from the game tick before,
    /// when vanilla unpacks them.
    pub(crate) fn due_ticks(
        &mut self,
        now: i64,
        starting: impl Fn(ChunkPos) -> bool,
        ticking: impl Fn(ChunkPos) -> bool,
    ) -> Vec<(ChunkPos, Tick)> {
        let chunks = &self.chunks;
        let there = |at| surrounded(chunks, at);
        // Both, before anything is run and schedules.
        self.ticks.unpack(|at| starting(at) && there(at));
        self.fluid_ticks.unpack(|at| starting(at) && there(at));
        self.set_tick_time(now);
        let chunks = &self.chunks;
        let unfinished: HashSet<ChunkPos> = self.unprocessed.iter().copied().collect();
        let due = self.ticks.take_due(MAX_TICKS, |at| {
            ticking(at) && !unfinished.contains(&at) && surrounded(chunks, at)
        });
        for &(at, _) in &due {
            self.ticks_changed(at);
        }
        self.due_now.clear();
        self.due_now
            .extend(due.iter().map(|(_, tick)| (tick.pos, tick.kind)));
        due
    }

    /// Whether `block` at `pos` has its tick still to run in this game tick
    /// (`willTickThisTick`).
    pub(crate) fn will_tick(&self, pos: [i32; 3], block: Block) -> bool {
        self.due_now.contains(&(pos, block))
    }

    /// The fluid ticks due, after [`Self::due_ticks`] of the same game tick.
    pub(crate) fn due_fluid_ticks(
        &mut self,
        ticking: impl Fn(ChunkPos) -> bool,
    ) -> Vec<(ChunkPos, Tick<Fluid>)> {
        let chunks = &self.chunks;
        let unfinished: HashSet<ChunkPos> = self.unprocessed.iter().copied().collect();
        let due = self.fluid_ticks.take_due(MAX_TICKS, |at| {
            ticking(at) && !unfinished.contains(&at) && surrounded(chunks, at)
        });
        for &(at, _) in &due {
            self.ticks_changed(at);
        }
        due
    }

    /// The block ticks of the box from `low` to `high`, for [`Self::paste_block_ticks`].
    pub(crate) fn block_ticks_in(&self, low: [i32; 3], high: [i32; 3]) -> Vec<Tick> {
        self.ticks.area(low, high)
    }

    /// `copyAreaFrom` of the block ticks: those of a box, of this dimension or another,
    /// wait `offset` further, where a chunk is loaded.
    pub(crate) fn paste_block_ticks(&mut self, ticks: Vec<Tick>, offset: [i32; 3]) {
        let chunks = &self.chunks;
        let loaded = |at| {
            chunks
                .get(&at)
                .is_some_and(|c| matches!(c, Some((Ok(_), _))))
        };
        for at in self.ticks.paste(ticks, offset, loaded) {
            self.ticks_changed(at);
        }
    }

    /// `scheduleTick` of a fluid, like [`Self::schedule_tick`].
    pub(crate) fn schedule_fluid_tick(&mut self, pos: [i32; 3], fluid: Fluid, delay: i32) {
        let at = ChunkPos {
            x: pos[0] >> 4,
            z: pos[2] >> 4,
        };
        let new =
            |ticks: &mut LevelTicks<Fluid>| ticks.schedule(at, pos, fluid, delay, NORMAL_PRIORITY);
        if self.get(at).is_some() && new(&mut self.fluid_ticks) {
            self.ticks_changed(at);
        }
    }

    /// The game time the delays of the scheduled ticks count from.
    pub(crate) fn set_tick_time(&mut self, now: i64) {
        self.tick_time = now;
        self.ticks.set_time(now);
        self.fluid_ticks.set_time(now);
    }

    /// What the light thread says of a requested chunk: [`Self::insert`] the first time, then its
    /// new light, whether it can be sent and whether it is `whole`. The blocks in memory are
    /// kept. A chunk whose file holds other levels than its whole light is to be written.
    pub fn lit(&mut self, pos: ChunkPos, loading: Loading, sendable: bool, whole: bool) {
        match (self.chunks.get_mut(&pos), &loading) {
            (None, _) => return,
            (Some(Some((Ok(chunk), _))), Ok(lit)) if !Arc::ptr_eq(&chunk.light, &lit.light) => {
                let chunk = Arc::make_mut(chunk);
                chunk.light = lit.light.clone();
                chunk.frame = OnceLock::new();
            }
            _ => {}
        }
        if sendable {
            self.held.remove(&pos);
        } else {
            self.held.insert(pos);
        }
        self.insert(pos, loading);
        if !whole {
            self.whole.remove(&pos);
            return;
        }
        self.whole.insert(pos);
        if let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&pos)
            && let Some(saved) = chunk.saved()
            && (saved.awaits_light() || !saved.has_levels_of(&chunk.light))
        {
            touch(chunk);
            self.mark_changed(pos);
        }
    }

    /// The light of `pos`, already given to [`Self::lit`], changed in these sections after block
    /// changes. The light its file holds is out of date, and is dropped if the new one is not
    /// whole (`ChunkHolder.sectionLightChanged`).
    pub fn relit(&mut self, pos: ChunkPos, changed: &ChangedSections) {
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&pos) else {
            return;
        };
        let sections = self.relit.entry(pos).or_default();
        for (mask, more) in [
            (&mut sections.sky, &changed.sky),
            (&mut sections.block, &changed.block),
        ] {
            for (byte, more) in mask.iter_mut().zip(more) {
                *byte |= more;
            }
        }
        // A generated chunk that nothing changed has no file.
        if chunk.saved.is_none() {
            return;
        }
        if !self.whole.contains(&pos) {
            Arc::make_mut(chunk).unlight();
        }
        touch(chunk);
        self.mark_changed(pos);
    }

    /// What [`Self::relit`] was told since the last call.
    pub fn take_relit(&mut self) -> HashMap<ChunkPos, ChangedSections> {
        std::mem::take(&mut self.relit)
    }

    /// The blocks written since the last call, in order: a batch for [`Self::applied`].
    pub fn take_written(&mut self) -> Vec<([i32; 3], BlockState)> {
        self.batches += u64::from(!self.written.is_empty());
        std::mem::take(&mut self.written)
    }

    /// The light of the first `batches` given by [`Self::take_written`] is back.
    pub fn applied(&mut self, batches: u64) {
        self.behind.retain(|_, &mut batch| batch > batches);
    }

    /// Whether the chunk at `at` still has marks of generation to do: vanilla starts to tick a
    /// chunk, and to spawn in it, only after the last (`ChunkHolder.getTickingChunk`).
    pub(crate) fn is_unfinished(&self, at: ChunkPos) -> bool {
        self.get(at)
            .is_some_and(|chunk| chunk.awaits_post_processing())
    }

    /// Whether the chunk at `at` has its 8 neighbours, so that it may tick.
    pub(crate) fn is_surrounded(&self, at: ChunkPos) -> bool {
        surrounded(&self.chunks, at)
    }

    /// The chunks which are there, in no order, with whether they hold a block which ticks at
    /// random.
    pub(crate) fn loaded_chunks(&self) -> impl Iterator<Item = (ChunkPos, bool)> {
        self.chunks.iter().filter_map(|(&pos, chunk)| {
            let chunk = chunk.as_ref()?.0.as_ref().ok()?;
            Some((pos, chunk.chunk.ticks_at_random()))
        })
    }

    /// Those with a block which ticks at random.
    #[cfg(test)]
    pub(crate) fn ticking_at_random(&self) -> impl Iterator<Item = ChunkPos> {
        let ticking = self.loaded_chunks().filter(|&(_, ticks)| ticks);
        ticking.map(|(pos, _)| pos)
    }

    /// The chunk at `pos`, if it can be sent.
    #[must_use]
    pub fn sendable(&self, pos: ChunkPos) -> Option<&Arc<LoadedChunk>> {
        self.get(pos).filter(|_| !self.held.contains(&pos))
    }

    /// The result of a request, ignored if it was abandoned or already served.
    pub fn insert(&mut self, pos: ChunkPos, loading: Loading) {
        if let Some(slot @ None) = self.chunks.get_mut(&pos) {
            self.arrivals += 1;
            // Arrived needing to be written: regenerated in place of a corrupted chunk.
            let unsaved = loading.as_ref().is_ok_and(|chunk| chunk.is_unsaved());
            if let Ok(chunk) = &loading
                && let Some(saved) = chunk.saved()
            {
                self.ticks.load(pos, saved.block_ticks().clone());
                self.fluid_ticks.load(pos, saved.fluid_ticks().clone());
                if saved.awaits_creatures() {
                    self.unpopulated.push_back(pos);
                }
            }
            if loading.as_ref().is_ok_and(|c| c.awaits_post_processing()) {
                self.unprocessed.push(pos);
            }
            *slot = Some((loading, self.arrivals));
            self.hold_tickers(pos);
            self.hold_spawners(pos);
            self.hold_workers(pos);
            self.hold_detectors(pos);
            self.hold_comparators(pos);
            self.hold_movers(pos);
            if unsaved {
                self.mark_changed(pos);
            }
        }
    }

    /// The chunks which may still await their first animals.
    pub(crate) fn unpopulated(&mut self) -> &mut VecDeque<ChunkPos> {
        &mut self.unpopulated
    }

    /// The entities which the generation of `pos` wrote, which its file no longer keeps.
    pub(crate) fn take_entities(&mut self, pos: ChunkPos) -> Vec<Compound> {
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&pos) else {
            return Vec::new();
        };
        if !chunk.saved().is_some_and(SavedChunk::keeps_entities) {
            return Vec::new();
        }
        let Some(saved) = &mut Arc::make_mut(chunk).saved else {
            return Vec::new();
        };
        let entities = saved.take_entities();
        touch(chunk);
        self.mark_changed(pos);
        entities
    }

    /// The first animals of `pos` have been made: it is written as `full`.
    pub(crate) fn set_populated(&mut self, pos: ChunkPos) {
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&pos) else {
            return;
        };
        if let Some(saved) = &mut Arc::make_mut(chunk).saved {
            saved.set_full();
            touch(chunk);
            self.mark_changed(pos);
        }
    }

    /// A number that changes with the blocks of `pos`, 0 if it is not there: whoever finds it
    /// unchanged can skip rereading them. Any block write will have to renew it.
    #[must_use]
    pub fn stamp(&self, pos: ChunkPos) -> u64 {
        match self.chunks.get(&pos) {
            Some(Some((Ok(_), stamp))) => *stamp,
            _ => 0,
        }
    }

    /// Requests again a chunk that could not be loaded, or that is still on its way: its response
    /// may date from before, and the failure it would bring would no longer be true. The new
    /// request makes the old response ignored.
    pub fn retry(&mut self, pos: ChunkPos) {
        if let Some(slot @ (None | Some((Err(_), _)))) = self.chunks.get_mut(&pos) {
            *slot = None;
            self.requests.push((pos, true));
        }
    }

    #[must_use]
    pub fn get(&self, pos: ChunkPos) -> Option<&Arc<LoadedChunk>> {
        self.chunks.get(&pos)?.as_ref()?.0.as_ref().ok()
    }

    /// What the chunk file keeps of the block entity at this position.
    #[must_use]
    pub fn block_entity(&self, [x, y, z]: [i32; 3]) -> Option<&Compound> {
        let pos = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        self.get(pos)?.saved()?.block_entity(x, y, z)
    }

    /// [`Self::block_entity`] with what is held written in it first: what the drops of a
    /// block which goes are made of. The entry of a container which is held lags behind.
    pub(crate) fn synced_block_entity(&mut self, pos @ [x, _, z]: [i32; 3]) -> Option<&Compound> {
        self.sync_containers(ChunkPos {
            x: x >> 4,
            z: z >> 4,
        });
        self.block_entity(pos)
    }

    /// Keeps the block entity of the bee nest at `pos`, which a tree brought with its bees.
    pub(crate) fn keep_bee_nest(&mut self, pos @ [x, _, z]: [i32; 3], bees: Vec<i32>) {
        let at = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&at) else {
            return;
        };
        Arc::make_mut(chunk).saved_mut().change_block_entities(
            &[(pos, bees)],
            |pos| bee_nest(pos, &[]),
            |entity, bees| *entity = bee_nest(pos, bees),
        );
    }

    /// Changes the block entity of the spawner at `pos`, and has the players told.
    pub(crate) fn write_spawner(
        &mut self,
        pos @ [x, y, z]: [i32; 3],
        edit: impl FnOnce(&mut Compound),
    ) -> bool {
        let at = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        self.sync_spawners(at);
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&at) else {
            return false;
        };
        touch(chunk);
        let saved = Arc::make_mut(chunk).saved_mut();
        let mut entry = saved.block_entity(x, y, z).map_or_else(
            || {
                let mut entry = Compound::new();
                entry.insert(
                    "id",
                    blazerod_nbt::Tag::String("minecraft:mob_spawner".into()),
                );
                for (key, value) in ["x", "y", "z"].into_iter().zip(pos) {
                    entry.insert(key, blazerod_nbt::Tag::Int(value));
                }
                entry
            },
            Compound::clone,
        );
        edit(&mut entry);
        saved.set_block_entity(entry);
        self.mark_changed(at);
        self.hold_spawner(pos);
        self.block_changes.push(pos);
        true
    }

    /// The spawner at `pos` shows something else: its entry says it, and those who see it
    /// are told at the end of the tick.
    pub(crate) fn show_spawner(&mut self, pos: [i32; 3]) {
        self.sync_spawners(containers::chunk_of(pos));
        self.block_changes.push(pos);
    }

    /// Writes `held` on the sign at `pos`: the chunk is to be saved, and those who see it
    /// are told at the end of the tick (`sendBlockUpdated`).
    pub(crate) fn write_sign(&mut self, pos @ [x, y, z]: [i32; 3], held: &Sign) {
        let at = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&at) else {
            return;
        };
        let Some(kind) = sign::kind(chunk.chunk.block(x, y, z).block()) else {
            return;
        };
        touch(chunk);
        let saved = Arc::make_mut(chunk).saved_mut();
        let entry = saved.block_entity(x, y, z);
        let mut entry = entry.map_or_else(|| sign::entity(kind, pos), Compound::clone);
        held.write(&mut entry);
        saved.set_block_entity(entry);
        self.mark_changed(at);
        self.block_changes.push(pos);
    }

    /// Puts `entity` in what the chunk keeps, as if it came from its file.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn keep_block_entity(&mut self, [x, _, z]: [i32; 3], entity: Compound) {
        let pos = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&pos) else {
            panic!("not loaded");
        };
        Arc::make_mut(chunk).saved_mut().set_block_entity(entity);
    }

    /// Has the file of the chunk at `pos` say that `ticks` were lived in it.
    #[cfg(test)]
    pub(crate) fn set_inhabited(&mut self, pos: ChunkPos, ticks: i64) {
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&pos) else {
            panic!("not loaded");
        };
        Arc::make_mut(chunk).saved_mut().inhabited_time = ticks;
    }

    /// Why `pos`, requested, cannot be loaded.
    #[must_use]
    pub fn failure(&self, pos: ChunkPos) -> Option<&Arc<str>> {
        self.chunks.get(&pos)?.as_ref()?.0.as_ref().err()
    }

    /// Requested and not yet arrived.
    #[must_use]
    pub fn is_pending(&self, pos: ChunkPos) -> bool {
        matches!(self.chunks.get(&pos), Some(None))
    }

    /// The number of chunks requested, arrived or not.
    #[must_use]
    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// Whether no chunk is loaded, asked for or still to be handed over.
    pub(crate) fn is_idle(&self) -> bool {
        self.chunks.is_empty() && self.requests.is_empty() && self.unloaded.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use blazerod_world::light::SectionLight;
    use blazerod_world::section::Section;

    use super::*;

    const POS: ChunkPos = ChunkPos { x: 1, z: 2 };

    fn chunk() -> Arc<LoadedChunk> {
        chunk_at(POS)
    }

    fn chunk_at(pos: ChunkPos) -> Arc<LoadedChunk> {
        let sections = (0..2).map(|_| Arc::new(Section::new(0, 1))).collect();
        let layers = || vec![SectionLight::Absent; 4].into_boxed_slice();
        let light = ChunkLight {
            sky: layers(),
            block: layers(),
        };
        Arc::new(LoadedChunk::new(
            Chunk::new(pos, 0, sections),
            Arc::new(light),
        ))
    }

    #[test]
    fn ticks_come_from_the_file_run_once_due_and_go_back_to_it() {
        let tick = |kind, pos, delay| SavedTick {
            kind,
            pos,
            delay,
            priority: 0,
        };
        let base = chunk();
        let mut saved = SavedChunk::new(base.chunk.clone(), (*base.light).clone());
        saved.set_block_ticks(Arc::new([tick(Block::STONE, [16, 0, 32], 3)]));
        let stored = Arc::new(LoadedChunk::stored(saved, base.light.clone()));
        let listed = |chunk: &Arc<LoadedChunk>| chunk.saved().unwrap().block_ticks().to_vec();

        let mut chunks = LoadedChunks::default();
        chunks.set_tick_time(100);
        chunks.want(POS, true);
        chunks.insert(POS, Ok(stored));
        // Without all 8 neighbours, its delays do not start.
        arrive_around(&mut chunks, POS, 7);
        assert!(chunks.due_ticks(102, |_| true, |_| true).is_empty());
        assert!(chunks.due_ticks(200, |_| true, |_| true).is_empty());
        chunks.set_tick_time(100);
        arrive_around(&mut chunks, POS, 8);
        assert!(chunks.due_ticks(102, |_| true, |_| true).is_empty());
        assert!(!chunks.get(POS).unwrap().is_unsaved());
        assert!(chunks.due_ticks(103, |_| true, |_| false).is_empty());
        assert_eq!(chunks.due_ticks(103, |_| true, |_| true).len(), 1);
        // Run, the file is not to list it any more.
        let written = chunks.take_changed(Instant::now());
        assert_eq!(listed(&written[0]), []);
        written[0].mark_saved();
        // Once per position and block, and nothing where no chunk is.
        chunks.schedule_tick([16, 1, 32], Block::CACTUS, 5, 0);
        chunks.schedule_tick([16, 1, 32], Block::CACTUS, 1, 0);
        chunks.schedule_tick([0, 1, 0], Block::CACTUS, 1, 0);
        // The tick scheduled alone has the chunk written.
        let written = chunks.take_changed(Instant::now());
        assert_eq!(listed(&written[0]).len(), 1);
        assert!(chunks.due_ticks(105, |_| true, |_| true).is_empty());
        chunks.want(POS, false);
        let released = chunks.take_unloaded();
        assert!(released[0].is_unsaved());
        let waiting = tick(Block::CACTUS, [16, 1, 32], 3);
        assert_eq!(listed(&released[0]), [waiting]);
        // Loaded again, it still waits, however long it was away.
        chunks.want(POS, true);
        chunks.set_tick_time(1000);
        chunks.insert(POS, Ok(released[0].clone()));
        assert!(chunks.due_ticks(1002, |_| true, |_| true).is_empty());
        assert_eq!(chunks.due_ticks(1003, |_| true, |_| true).len(), 1);

        // A generated chunk gets a file for its tick.
        chunks.want(POS, false);
        chunks.take_unloaded();
        chunks.want(POS, true);
        chunks.insert(POS, Ok(chunk()));
        chunks.schedule_tick([16, 1, 32], Block::CACTUS, 5, 0);
        chunks.want(POS, false);
        assert_eq!(listed(&chunks.take_unloaded()[0]).len(), 1);
    }

    #[test]
    fn fluid_ticks_go_back_to_the_file_and_wait_there() {
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        chunks.insert(POS, Ok(chunk()));
        arrive_around(&mut chunks, POS, 8);
        chunks.due_ticks(100, |_| true, |_| true);
        chunks.schedule_fluid_tick([16, 1, 32], Fluid::WATER, 5);
        chunks.want(POS, false);
        let released = chunks.take_unloaded();
        let waiting = released[0].saved().unwrap().fluid_ticks();
        assert_eq!((waiting.len(), waiting[0].delay), (1, 5));
        chunks.want(POS, true);
        chunks.due_ticks(1000, |_| true, |_| true);
        chunks.insert(POS, Ok(released[0].clone()));
        chunks.due_ticks(1002, |_| true, |_| true);
        assert!(chunks.due_fluid_ticks(|_| true).is_empty());
        chunks.due_ticks(1006, |_| true, |_| true);
        assert_eq!(chunks.due_fluid_ticks(|_| true).len(), 1);
    }

    #[test]
    fn fluid_ticks_come_from_the_file_count_down_and_go_back_to_it() {
        let tick = |delay| SavedTick {
            kind: Fluid::WATER,
            pos: [16, 0, 32],
            delay,
            priority: 0,
        };
        let base = chunk();
        let mut saved = SavedChunk::new(base.chunk.clone(), (*base.light).clone());
        saved.set_fluid_ticks(Arc::new([tick(10)]));
        let stored = Arc::new(LoadedChunk::stored(saved, base.light.clone()));
        let listed = |chunk: &Arc<LoadedChunk>| chunk.saved().unwrap().fluid_ticks().to_vec();

        let mut chunks = LoadedChunks::default();
        chunks.set_tick_time(100);
        chunks.want(POS, true);
        chunks.insert(POS, Ok(stored));
        arrive_around(&mut chunks, POS, 8);
        assert!(chunks.due_ticks(104, |_| true, |_| true).is_empty());
        chunks.want(POS, false);
        assert_eq!(listed(&chunks.take_unloaded()[0]), [tick(6)]);
        // They left with the chunk: the next one here has none.
        chunks.want(POS, true);
        chunks.insert(POS, Ok(chunk()));
        chunks.schedule_tick([16, 1, 32], Block::CACTUS, 5, 0);
        chunks.want(POS, false);
        assert_eq!(listed(&chunks.take_unloaded()[0]), []);
    }

    /// Has the first `count` of the 8 neighbours of `pos` arrive, the eighth being unreadable.
    fn arrive_around(chunks: &mut LoadedChunks, pos: ChunkPos, count: usize) {
        let around = (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z)));
        for (x, z) in around.filter(|&at| at != (0, 0)).take(count) {
            let at = ChunkPos {
                x: pos.x + x,
                z: pos.z + z,
            };
            let loading = match (x, z) {
                (1, 1) => Err("too old".into()),
                _ => Ok(chunk_at(at)),
            };
            chunks.want(at, true);
            chunks.insert(at, loading);
        }
    }

    #[test]
    fn a_game_tick_takes_at_most_65536_block_ticks() {
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        chunks.insert(POS, Ok(chunk()));
        arrive_around(&mut chunks, POS, 8);
        for i in 0..=MAX_TICKS as i32 {
            chunks.schedule_tick([16, i, 32], Block::STONE, 0, 0);
        }
        assert_eq!(chunks.due_ticks(1, |_| true, |_| true).len(), 65_536);
        assert_eq!(chunks.due_ticks(2, |_| true, |_| true).len(), 1);
    }

    #[test]
    fn a_scheduled_tick_waits_for_the_eight_neighbours() {
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        chunks.insert(POS, Ok(chunk()));
        arrive_around(&mut chunks, POS, 7);
        chunks.schedule_tick([16, 1, 32], Block::CACTUS, 0, 0);
        chunks.schedule_fluid_tick([16, 2, 32], Fluid::WATER, 0);
        assert!(chunks.due_ticks(1, |_| true, |_| true).is_empty());
        assert!(chunks.due_fluid_ticks(|_| true).is_empty());
        arrive_around(&mut chunks, POS, 8);
        assert_eq!(chunks.due_ticks(2, |_| true, |_| true).len(), 1);
        assert_eq!(chunks.due_fluid_ticks(|_| true).len(), 1);
    }

    /// Its blocks written before their light is back, the copy handed over still has its ticks.
    #[test]
    fn the_copy_written_while_the_light_is_behind_has_the_ticks() {
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        chunks.insert(POS, Ok(chunk()));
        chunks.set_block(POS, (0, 0, 0), Block::STONE.default_state());
        chunks.schedule_tick([16, 0, 32], Block::STONE, 5, 0);
        let written = chunks.take_changed(Instant::now());
        assert_eq!(written[0].saved().unwrap().block_ticks().len(), 1);
    }

    #[test]
    fn a_lit_chunk_is_sent_once_its_neighbours_are_and_keeps_its_blocks() {
        let mut chunks = LoadedChunks::default();
        let stone = Block::STONE.default_state();
        chunks.want(POS, true);
        let first = chunk();
        chunks.lit(POS, Ok(first.clone()), false, false);
        assert!(chunks.get(POS).is_some() && chunks.sendable(POS).is_none());
        chunks.set_block(POS, (0, 0, 0), stone);
        // Lit again, from the blocks the light thread holds.
        let mut relit = (*first).clone();
        relit.light = Arc::new((*first.light).clone());
        chunks.lit(POS, Ok(Arc::new(relit.clone())), true, false);
        let held = chunks.sendable(POS).unwrap();
        assert!(Arc::ptr_eq(&held.light, &relit.light));
        assert_eq!(held.chunk.block(0, 0, 0), stone);
        // Released, it is said to the light thread and no longer held back.
        chunks.lit(POS, Ok(chunk()), false, false);
        chunks.take_requests();
        chunks.want(POS, false);
        assert_eq!(chunks.take_requests(), [(POS, false)]);
        chunks.want(POS, true);
        chunks.insert(POS, Ok(chunk()));
        assert!(chunks.sendable(POS).is_some());
        // Its computed light is not saved as correct, whatever else happens to its blocks.
        let replacing = Arc::into_inner(chunk()).unwrap().replacing();
        assert!(!replacing.saved().unwrap().light_is_correct());
        // What was not asked for is not kept, not even as held back.
        chunks.want(POS, false);
        chunks.lit(POS, Ok(chunk()), false, false);
        chunks.want(POS, true);
        chunks.insert(POS, Ok(chunk()));
        assert!(chunks.sendable(POS).is_some());
    }

    /// The layer of a section is the next one after that of the section below the world.
    #[test]
    fn brightness_reads_the_layer_of_the_section_and_the_cell_of_the_position() {
        use crate::collision::BlockView;
        let mut data = [0; 2048];
        // x 3, y 1, z 2 in the section.
        data[(1 << 8 | 2 << 4 | 3) / 2] = 0x70;
        let mut lit = (*chunk()).clone();
        let light = Arc::make_mut(&mut lit.light);
        light.sky.fill(SectionLight::Uniform(0));
        light.block[2] = SectionLight::Data(Arc::new(data));
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        chunks.insert(POS, Ok(Arc::new(lit)));
        assert_eq!(chunks.brightness(16 + 3, 16 + 1, 32 + 2), 7);
        assert_eq!(chunks.brightness(16 + 2, 16 + 1, 32 + 2), 0);
        assert_eq!(chunks.brightness(16 + 3, 1, 32 + 2), 0);
    }

    #[test]
    fn a_chunk_whose_light_changed_is_written_without_it() {
        let base = chunk();
        let mut saved = SavedChunk::new(base.chunk.clone(), (*base.light).clone());
        saved.light_correct = true;
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        chunks.insert(
            POS,
            Ok(Arc::new(LoadedChunk::stored(saved, base.light.clone()))),
        );
        let mut changed = ChangedSections::default();
        changed.sky[1] = 1;
        chunks.relit(POS, &changed);
        changed.sky[1] = 2;
        chunks.relit(POS, &changed);
        let held = chunks.get(POS).unwrap();
        assert!(held.is_unsaved() && !held.saved().unwrap().light_is_correct());
        assert_eq!(chunks.take_relit()[&POS].sky[1], 3);
        assert_eq!(chunks.take_changed(Instant::now()).len(), 1);
        assert!(chunks.take_relit().is_empty());
    }

    /// A chunk of [`POS`] with a file which says its light is right.
    fn stored() -> Arc<LoadedChunk> {
        let base = chunk();
        let mut saved = SavedChunk::new(base.chunk.clone(), (*base.light).clone());
        saved.light_correct = true;
        Arc::new(LoadedChunk::stored(saved, base.light.clone()))
    }

    #[test]
    fn a_point_of_interest_follows_the_blocks_north_and_west() {
        let pos = ChunkPos { x: -2, z: -3 };
        let mut chunk = chunk_at(pos);
        let loaded = Arc::make_mut(&mut chunk);
        let bell = Block::BELL.default_state();
        loaded.set_block(-17, 5, -33, bell).unwrap();
        let kind = |loaded: &LoadedChunk| loaded.pois().get([-17, 5, -33]).map(|p| p.kind.name);
        assert_eq!(kind(loaded), Some("minecraft:meeting"));
        // A chunk which arrives with its blocks has them already.
        let arrived = LoadedChunk::new(loaded.chunk.clone(), loaded.light.clone());
        assert_eq!(kind(&arrived), Some("minecraft:meeting"));
        loaded.set_block(-17, 5, -33, Block::STONE.default_state());
        assert_eq!(kind(loaded), None);
    }

    /// `of`, with this sky light in its second layer.
    fn relit(of: &LoadedChunk, level: u8) -> Loading {
        let mut light = (*of.light).clone();
        light.sky[1] = SectionLight::Uniform(level);
        let mut relit = of.clone();
        relit.light = Arc::new(light);
        Ok(Arc::new(relit))
    }

    fn correct(chunk: &LoadedChunk) -> bool {
        chunk.saved().unwrap().light_is_correct()
    }

    /// A decorated chunk is written at `light` once its light is whole, also when its file
    /// already holds these levels, and as `features` with no light before.
    #[test]
    fn a_decorated_chunk_reaches_light_with_its_whole_light() {
        // The second as of vanilla: a file which says its light is right, too early.
        for (status, correct) in [
            (ChunkStatus::FEATURES, false),
            (ChunkStatus::INITIALIZE_LIGHT, true),
        ] {
            let base = chunk();
            let mut saved = SavedChunk::new(base.chunk.clone(), (*base.light).clone());
            saved.status = status;
            saved.light_correct = correct;
            let decorated = Arc::new(LoadedChunk::stored(saved, base.light.clone()));
            let mut chunks = LoadedChunks::default();
            chunks.want(POS, true);
            chunks.lit(POS, Ok(decorated.clone()), true, false);
            assert!(!chunks.get(POS).unwrap().is_unsaved());
            chunks.lit(POS, Ok(decorated), true, true);
            let [written] = &chunks.take_changed(Instant::now())[..] else {
                panic!("not written");
            };
            let written = written.saved().unwrap();
            assert_eq!(written.status, ChunkStatus::LIGHT);
            assert!(written.saved_light().is_some());
        }
    }

    #[test]
    fn whole_light_is_written_with_the_chunk() {
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        // The levels of the file: nothing to write.
        chunks.lit(POS, Ok(stored()), true, true);
        assert!(!chunks.get(POS).unwrap().is_unsaved());
        // Others, not whole: the file is left as it is.
        chunks.lit(POS, relit(&stored(), 3), true, false);
        assert!(!chunks.get(POS).unwrap().is_unsaved());
        // Whole: written.
        chunks.lit(POS, relit(&stored(), 7), true, true);
        let [written] = &chunks.take_changed(Instant::now())[..] else {
            panic!("not written");
        };
        assert!(correct(written));
        assert_eq!(
            written.saved().unwrap().light.sky[1],
            SectionLight::Uniform(7)
        );
        // Due for its light, then a block next to it: the light of its file no longer is right.
        chunks.lit(POS, relit(&stored(), 9), true, true);
        let next = ChunkPos {
            x: POS.x + 1,
            ..POS
        };
        chunks.want(next, true);
        chunks.insert(next, Ok(chunk_at(next)));
        let stone = Block::STONE.default_state();
        chunks.set_block(next, (0, 0, 0), stone).unwrap();
        let early = chunks.take_changed(Instant::now());
        assert!(early.iter().all(|chunk| !correct(chunk)));
    }

    #[test]
    fn a_written_block_holds_back_the_light_around_until_it_is_back() {
        let stone = Block::STONE.default_state();
        let next = ChunkPos {
            x: POS.x + 1,
            ..POS
        };
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        chunks.want(next, true);
        chunks.lit(POS, Ok(stored()), true, true);
        chunks.lit(next, Ok(chunk_at(next)), true, true);
        chunks.set_block(next, (0, 0, 0), stone).unwrap();
        chunks.set_block(POS, (0, 0, 0), stone).unwrap();
        assert_eq!(chunks.take_written().len(), 2);
        // Not handed over during play.
        assert!(chunks.take_due(Instant::now(), usize::MAX).is_empty());
        // A full save waits for nothing: without the light, then again with it.
        let early = chunks.take_changed(Instant::now());
        assert_eq!(early.len(), 2);
        assert!(early.iter().all(|chunk| !correct(chunk)));
        early.iter().for_each(|chunk| chunk.mark_saved());
        chunks.applied(1);
        let late = chunks.take_changed(Instant::now());
        assert_eq!(late.len(), 2);
        assert!(late.iter().all(|chunk| correct(chunk)));

        // Let go before the light is back: a neighbor, even unchanged, is written without it.
        chunks.lit(POS, Ok(stored()), true, true);
        chunks.set_block(next, (0, 1, 0), stone).unwrap();
        chunks.take_written();
        chunks.want(POS, false);
        let unloaded = chunks.take_unloaded();
        assert!(unloaded[0].is_unsaved() && !correct(&unloaded[0]));
    }

    /// The light of the file is that of before a change, and the chunk no longer has a whole one
    /// to replace it with: it must not be written as right.
    #[test]
    fn a_chunk_no_longer_whole_does_not_keep_an_older_light() {
        let mut changed = ChangedSections::default();
        changed.sky[0] = 0b10;
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        chunks.lit(POS, Ok(stored()), true, true);
        chunks.lit(POS, relit(&stored(), 7), true, true);
        chunks.relit(POS, &changed);
        // A neighbor is let go before the chunk is written.
        chunks.lit(POS, relit(&stored(), 7), false, false);
        let [written] = &chunks.take_changed(Instant::now())[..] else {
            panic!("not written");
        };
        assert!(!correct(written));

        // As on disk, it is left there.
        chunks.want(POS, false);
        chunks.take_unloaded();
        chunks.want(POS, true);
        chunks.lit(POS, relit(&stored(), 7), false, false);
        chunks.want(POS, false);
        assert!(!chunks.take_unloaded()[0].is_unsaved());
    }

    /// The writer marks the version it holds saved once it is on disk: what has changed since is
    /// still to be written, on the next handover as on release.
    #[test]
    fn a_change_made_during_a_write_is_written_too() {
        type Change<'a> = &'a dyn Fn(&mut LoadedChunks);
        let mut sections = ChangedSections::default();
        sections.sky[0] = 0b10;
        // Light that is there before the write, and only known to be right during it.
        let light = relit(&stored(), 9);
        let changes: [(bool, Change); 3] = [
            (true, &|chunks| {
                chunks.schedule_tick([16, 0, 32], Block::STONE, 5, 0);
            }),
            (true, &|chunks| chunks.relit(POS, &sections)),
            (false, &|chunks| chunks.lit(POS, light.clone(), true, true)),
        ];
        for (number, (whole, change)) in changes.into_iter().enumerate() {
            for released in [false, true] {
                let mut chunks = LoadedChunks::default();
                chunks.want(POS, true);
                chunks.lit(POS, Ok(stored()), true, whole);
                chunks.lit(POS, light.clone(), true, whole);
                chunks.set_block(POS, (0, 0, 0), Block::STONE.default_state());
                chunks.take_written();
                chunks.applied(1);
                let written = chunks.take_changed(Instant::now());
                assert_eq!(written.len(), 1);
                change(&mut chunks);
                written[0].mark_saved();
                let again = if released {
                    chunks.want(POS, false);
                    chunks.take_unloaded()
                } else {
                    chunks.take_changed(Instant::now())
                };
                let unsaved = again.first().is_some_and(|chunk| chunk.is_unsaved());
                assert!(unsaved, "change {number}, released: {released}");
            }
        }
    }

    /// A chunk that is not whole has no light to be saved as right, however it was before.
    #[test]
    fn light_is_given_to_the_file_only_while_the_chunk_is_whole() {
        let stone = Block::STONE.default_state();
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        chunks.lit(POS, Ok(stored()), true, true);
        chunks.lit(POS, Ok(stored()), false, false);
        chunks.set_block(POS, (0, 0, 0), stone).unwrap();
        chunks.take_written();
        chunks.applied(1);
        let [written] = &chunks.take_changed(Instant::now())[..] else {
            panic!("not written");
        };
        assert!(!correct(written));
    }

    /// The blocks never wait long for the light, and the light is written once it is there.
    #[test]
    fn steady_writes_do_not_keep_a_chunk_from_its_file() {
        let stone = Block::STONE.default_state();
        let next = ChunkPos {
            x: POS.x + 1,
            ..POS
        };
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        chunks.want(next, true);
        chunks.lit(POS, Ok(stored()), true, true);
        chunks.lit(next, Ok(chunk_at(next)), true, true);
        chunks.set_block(POS, (0, 0, 0), stone).unwrap();
        let start = Instant::now();
        let mut written = Vec::new();
        let mut y = 0;
        // 25 s of ticks, a block next door on each, whose light is never back in time.
        for tick in 0..500 {
            chunks.set_block(next, (0, y, 0), stone);
            chunks.set_block(next, (0, y, 0), Block::AIR.default_state());
            y = (y + 1) % 16;
            for chunk in chunks.take_due(start + tick * Duration::from_millis(50), 20) {
                chunk.mark_saved();
                if chunk.chunk.pos() == POS {
                    assert!(!correct(&chunk));
                    written.push(tick);
                }
            }
        }
        // After one second, then every ten.
        assert_eq!(written, [20, 220, 420]);
        chunks.take_written();
        chunks.applied(1);
        let late = chunks.take_due(start + Duration::from_secs(60), 20);
        assert!(
            late.iter()
                .any(|chunk| chunk.chunk.pos() == POS && correct(chunk))
        );
    }

    /// A wait that ended with the light does not count against the next one.
    #[test]
    fn the_wait_for_the_light_starts_again_with_each_write() {
        let stone = Block::STONE.default_state();
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        chunks.lit(POS, Ok(stored()), true, true);
        let start = Instant::now();
        chunks.set_block(POS, (0, 0, 0), stone).unwrap();
        assert!(chunks.take_due(start, 20).is_empty());
        chunks.take_written();
        chunks.applied(1);
        assert_eq!(chunks.take_due(start, 20).len(), 1);
        chunks.set_block(POS, (0, 1, 0), stone).unwrap();
        assert!(
            chunks
                .take_due(start + Duration::from_secs(60), 20)
                .is_empty()
        );
    }

    /// Writes counted in batches: the answer to one does not stand for the next.
    #[test]
    fn a_write_after_a_batch_was_taken_is_still_behind() {
        let stone = Block::STONE.default_state();
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        chunks.lit(POS, Ok(stored()), true, true);
        chunks.set_block(POS, (0, 0, 0), stone).unwrap();
        chunks.take_written();
        chunks.set_block(POS, (0, 1, 0), stone).unwrap();
        chunks.applied(1);
        assert!(chunks.take_due(Instant::now(), 20).is_empty());
        chunks.take_written();
        chunks.applied(1);
        assert!(chunks.take_due(Instant::now(), 20).is_empty());
        chunks.applied(2);
        assert_eq!(chunks.take_due(Instant::now(), 20).len(), 1);
    }

    #[test]
    fn a_chunk_let_go_is_given_back_only_if_it_changed() {
        let mut chunks = LoadedChunks::default();
        let stone = Block::STONE.default_state();
        chunks.want(POS, true);
        chunks.insert(POS, Ok(chunk()));
        chunks.unload_all();
        assert!(chunks.take_unloaded().is_empty() && chunks.is_empty());

        chunks.want(POS, true);
        let shared = chunk();
        chunks.insert(POS, Ok(shared.clone()));
        shared.frame.set(Box::default()).unwrap();
        // What changes nothing neither copies nor marks the chunk.
        let air = Block::AIR.default_state();
        assert_eq!(chunks.set_block(POS, (0, 0, 0), air), None);
        assert_eq!(chunks.set_block(POS, (0, -1, 0), stone), None);
        assert!(!chunks.get(POS).unwrap().is_unsaved());

        let before = chunks.stamp(POS);
        assert_eq!(chunks.set_block(POS, (0, 0, 0), stone), Some(air));
        let changed = chunks.get(POS).unwrap().clone();
        // Whoever held its blocks must reread them.
        assert!(chunks.stamp(POS) != before);
        assert!(changed.is_unsaved() && changed.frame.get().is_none());
        assert_eq!(changed.saved().unwrap().chunk().block(0, 0, 0), stone);
        // The frame of a chunk that nobody else holds, hence changed in place, is stale too.
        changed.frame.set(Box::default()).unwrap();
        drop(changed);
        chunks.set_block(POS, (0, 1, 0), stone).unwrap();
        let changed = chunks.get(POS).unwrap().clone();
        assert!(changed.frame.get().is_none());
        // Whoever held the old version keeps it.
        assert!(!shared.is_unsaved() && shared.chunk.block(0, 0, 0) == air);
        chunks.want(POS, false);
        let unloaded = chunks.take_unloaded();
        assert!(unloaded.len() == 1 && Arc::ptr_eq(&unloaded[0], &changed));
        assert!(chunks.take_unloaded().is_empty());
    }

    /// Writes a block and lets its light come back, without which the chunk is not due.
    fn write(chunks: &mut LoadedChunks, pos: ChunkPos, y: i32) {
        let stone = Block::STONE.default_state();
        chunks.set_block(pos, (0, y, 0), stone).unwrap();
        chunks.take_written();
        chunks.applied(u64::MAX);
    }

    /// A chunk loaded at `x`, and changed.
    fn change(chunks: &mut LoadedChunks, x: i32, y: i32) {
        let pos = ChunkPos { x, z: 0 };
        chunks.want(pos, true);
        chunks.insert(pos, Ok(chunk_at(pos)));
        write(chunks, pos, y);
    }

    /// What the writer thread does, to know which one is handed over.
    fn written(due: Vec<Arc<LoadedChunk>>) -> Vec<i32> {
        due.iter()
            .map(|chunk| {
                chunk.mark_saved();
                chunk.chunk.pos().x
            })
            .collect()
    }

    #[test]
    fn changed_chunks_are_due_in_order_and_at_most_max_at_once() {
        let mut chunks = LoadedChunks::default();
        for x in [3, 1, 2] {
            change(&mut chunks, x, 0);
        }
        let now = Instant::now();
        let delay = Duration::from_secs(10);
        assert_eq!(written(chunks.take_due(now, 2)), [3, 1]);
        assert_eq!(written(chunks.take_due(now, 2)), [2]);
        // Nothing changed since: nothing to write, even on a full save.
        assert!(chunks.take_due(now + delay, 2).is_empty());
        assert!(chunks.take_changed(now).is_empty());
    }

    #[test]
    fn a_chunk_waits_ten_seconds_between_two_writes_but_not_for_a_full_save() {
        let mut chunks = LoadedChunks::default();
        change(&mut chunks, 0, 0);
        let start = Instant::now();
        // Written here and not taken from `SAVE_DELAY`: it is vanilla's value that is being proven.
        let delay = Duration::from_secs(10);
        assert_eq!(written(chunks.take_due(start, 20)), [0]);
        let pos = ChunkPos { x: 0, z: 0 };
        write(&mut chunks, pos, 1);
        let early = start + delay - Duration::from_millis(1);
        assert!(chunks.take_due(early, 20).is_empty());
        assert_eq!(written(chunks.take_due(start + delay, 20)), [0]);
        // A full save does not wait, and restarts the delay.
        write(&mut chunks, pos, 2);
        assert_eq!(written(chunks.take_changed(early)), [0]);
        write(&mut chunks, pos, 3);
        assert!(chunks.take_due(early, 20).is_empty());
        // Released, it loses its delay, and leaves with the released chunks.
        chunks.want(pos, false);
        assert_eq!(written(chunks.take_unloaded()), [0]);
        assert!(chunks.delayed.is_empty());
        change(&mut chunks, 0, 4);
        assert_eq!(written(chunks.take_due(early, 20)), [0]);
    }

    /// A chunk regenerated in place of a corrupted one must be written as soon as it arrives.
    #[test]
    fn a_chunk_which_arrives_unsaved_is_due() {
        let mut chunks = LoadedChunks::default();
        chunks.want(POS, true);
        let regenerated = Arc::unwrap_or_clone(chunk()).replacing();
        chunks.insert(POS, Ok(Arc::new(regenerated)));
        assert_eq!(chunks.take_due(Instant::now(), 20).len(), 1);
    }

    /// Levels spread over several ticks (`follow`): a changed chunk can leave, then come back,
    /// before having been handed over.
    #[test]
    fn a_chunk_let_go_before_it_is_due_leaves_no_trace_in_the_lists() {
        let mut chunks = LoadedChunks::default();
        change(&mut chunks, 0, 0);
        chunks.want(ChunkPos { x: 0, z: 0 }, false);
        assert_eq!(written(chunks.take_unloaded()), [0]);
        assert!(chunks.take_due(Instant::now(), 20).is_empty());
        assert!(chunks.changed.is_empty() && chunks.queued.is_empty());
        // Left then came back without the list having been looked at: a single handover.
        change(&mut chunks, 0, 1);
        chunks.want(ChunkPos { x: 0, z: 0 }, false);
        change(&mut chunks, 0, 2);
        assert_eq!(written(chunks.take_due(Instant::now(), 20)), [0]);
        assert!(chunks.changed.is_empty() && chunks.queued.is_empty());
    }
}
