//! What decorations make for a chunk they cannot write reaches its file.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_game::generation::{Generator, Stored};
use blazerod_game::loaded_chunks::LoadedChunk;
use blazerod_nbt::{Compound, Tag, read_named};
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::flat::FlatSettings;
use blazerod_world::light::ChunkLight;
use blazerod_world::region::Compression;
use blazerod_world::save::WorldDir;
use blazerod_world::saved_chunk::{SavedChunk, Unfinished};

use super::*;
use crate::scratch::Scratch;
use crate::test_dir;
use crate::world::flat_generator;

const POS: ChunkPos = ChunkPos { x: 1, z: 2 };

/// A flat world for whose chunk [`POS`] something is made, which is counted.
struct Making {
    flat: Box<dyn Generator>,
    kept: Arc<Mutex<usize>>,
    /// How many times it was given structures to write in.
    asked: Arc<Mutex<usize>>,
}

impl Generator for Making {
    fn generate(&self, pos: ChunkPos) -> (Chunk, Option<Arc<Unfinished>>) {
        self.flat.generate(pos)
    }

    fn generate_beside(
        &self,
        pos: ChunkPos,
        stored: Stored<'_>,
    ) -> (Chunk, Option<Arc<Unfinished>>) {
        self.flat.generate_beside(pos, stored)
    }

    fn made_chunks(&self) -> Vec<ChunkPos> {
        let kept = *self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if kept > 0 { vec![POS] } else { Vec::new() }
    }

    fn keeps_made(&self, pos: ChunkPos) -> bool {
        self.made_chunks().contains(&pos)
    }

    fn write_made(&self, pos: ChunkPos, structures: &mut Compound) -> usize {
        *self.asked.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        let kept = *self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if pos == POS && kept > 0 {
            structures.insert("Made", Tag::Int(1));
            kept
        } else {
            0
        }
    }

    fn forget_made(&self, _: ChunkPos, written: usize) {
        *self.kept.lock().unwrap_or_else(PoisonError::into_inner) -= written;
    }
}

struct World {
    source: Arc<Source>,
    kept: Arc<Mutex<usize>>,
    asked: Arc<Mutex<usize>>,
    _dir: Scratch,
}

impl World {
    fn new(name: &str) -> Self {
        let dir = test_dir(name);
        let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();
        let flat = flat_generator(&FlatSettings::default_with(plains));
        let kept = Arc::<Mutex<usize>>::default();
        let asked = Arc::<Mutex<usize>>::default();
        let making = Making {
            flat: Box::new(flat),
            kept: kept.clone(),
            asked: asked.clone(),
        };
        let folder = WorldDir::open(&dir).unwrap();
        let source = Arc::new(Source::new(&folder, making).unwrap());
        std::fs::create_dir_all(&source.folder).unwrap();
        Self {
            source,
            kept,
            asked,
            _dir: dir,
        }
    }

    fn saver(&self) -> Saver {
        let wait = Duration::from_millis(10);
        Saver::timed(&self.source, Compression::Deflate, false, wait, wait).unwrap()
    }

    /// The chunk as the game holds it, with `structures` and changed.
    fn held(&self) -> Arc<LoadedChunk> {
        let loaded = self.source.load(&mut self.source.regions(), POS).unwrap();
        let light = ChunkLight::clone(&loaded.light);
        let mut saved = SavedChunk::new(loaded.chunk.clone(), light);
        saved.set_structures(Compound::new());
        let light = Arc::new(saved.light.clone());
        Arc::new(LoadedChunk::stored(saved, light).replacing())
    }

    /// Whether the file of the chunk has what was made.
    fn written(&self) -> bool {
        let Some(read) = self.source.regions().regions.read(POS).unwrap() else {
            return false;
        };
        let (root, _) = read_named(&read, u64::MAX).unwrap();
        matches!(root.get("structures"), Some(Tag::Compound(s)) if s.get("Made").is_some())
    }

    fn make(&self, count: usize) {
        *self.kept.lock().unwrap() = count;
    }

    fn left(&self) -> usize {
        *self.kept.lock().unwrap()
    }
}

#[test]
fn a_saved_chunk_is_rewritten_with_what_was_made_which_is_then_let_go() {
    let world = World::new("made-saved");
    let saver = world.saver();
    saver.save(vec![world.held()], 0);
    saver.settle();
    assert!(!world.written());
    world.make(2);
    saver.handle().made(vec![POS]);
    saver.settle();
    assert!(world.written());
    assert_eq!(world.left(), 0);
    saver.close();
}

/// The game's copy has not got it: it is kept while the game holds the chunk, for what the
/// game saves later.
#[test]
fn what_is_made_for_a_chunk_of_the_game_is_kept_until_it_lets_go() {
    let world = World::new("made-held");
    let saver = world.saver();
    saver.holds(&[(POS, true)]);
    saver.save(vec![world.held()], 0);
    world.make(1);
    saver.handle().made(vec![POS]);
    saver.settle();
    assert!(world.written());
    assert_eq!(world.left(), 1);
    saver.save(vec![world.held()], 1);
    saver.settle();
    assert!(world.written(), "the game's save took it away");
    assert_eq!(world.left(), 1);
    saver.holds(&[(POS, false)]);
    saver.settle();
    assert!(world.written());
    assert_eq!(world.left(), 0);
    saver.close();
}

#[test]
fn what_is_made_before_the_chunk_has_a_file_goes_into_its_first_save() {
    let world = World::new("made-first");
    let saver = world.saver();
    world.make(1);
    saver.handle().made(vec![POS]);
    saver.settle();
    assert_eq!(world.left(), 1);
    saver.save(vec![world.held()], 0);
    saver.settle();
    assert!(world.written());
    assert_eq!(world.left(), 0);
    saver.close();
}

/// `save-off` leaves the file as it is, and a stop writes what is still kept.
#[test]
fn a_held_writer_leaves_the_file_and_a_stop_writes_it() {
    for stop in [false, true] {
        let world = World::new("made-off");
        let mut saver = world.saver();
        saver.save(vec![world.held()], 0);
        saver.settle();
        saver.hold(true);
        world.make(1);
        saver.handle().made(vec![POS]);
        saver.settle();
        assert!(!world.written());
        if stop {
            saver.close();
        } else {
            saver.hold(false);
            saver.settle();
            assert!(world.written());
            saver.close();
        }
        assert!(world.written(), "{stop}");
        assert_eq!(world.left(), 0);
    }
}

/// Once by the encoding of the save: its file is not read back, nor at its release.
#[test]
fn a_chunk_with_nothing_kept_is_not_read_back() {
    let world = World::new("made-nothing");
    let saver = world.saver();
    saver.holds(&[(POS, true)]);
    saver.save(vec![world.held()], 0);
    saver.settle();
    saver.holds(&[(POS, false)]);
    saver.handle().made(vec![POS]);
    saver.settle();
    assert_eq!(*world.asked.lock().unwrap(), 1);
    saver.close();
}
