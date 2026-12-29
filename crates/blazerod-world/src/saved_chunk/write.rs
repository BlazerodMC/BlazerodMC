//! [`SavedChunk::write`] (`SerializableChunkData.write`), and what a block change makes wrong in
//! the kept data, decided at the time of the change.

use std::collections::HashMap;

use blazerod_data::{Block, BlockState, ChunkStatus, synced};
use blazerod_nbt::{Compound, Tag};

use std::sync::Arc;

use super::{
    Dimension, HEIGHTMAPS, SavedChunk, Unfinished, compound, full_name, kept, number,
    preserved::rest,
};
use crate::{
    chunk::Chunk,
    heightmap::HeightmapType,
    light::{ChunkLight, SectionLight},
    save::DATA_VERSION,
    section::Container,
    ticks::SavedTick,
};

/// The generation heightmaps, with the heightmap of [`HeightmapType::ALL`] that has the same rule.
pub(super) const WORLDGEN_HEIGHTMAPS: [(&str, HeightmapType); 2] = [
    ("WORLD_SURFACE_WG", HeightmapType::WorldSurface),
    ("OCEAN_FLOOR_WG", HeightmapType::OceanFloor),
];

/// The keys of an unfinished chunk that describe its blocks: they no longer make sense once the
/// blocks are replaced.
const OF_THE_TERRAIN: [&str; 9] = [
    "block_entities",
    "entities",
    "block_ticks",
    "fluid_ticks",
    "PostProcessing",
    "UpgradeData",
    "Heightmaps",
    "blending_data",
    "retrogen",
];

/// `LightEngine.hasDifferentLightProperties`.
fn changes_light(old: BlockState, new: BlockState) -> bool {
    let shape = |s: BlockState| s.shape_light_occlusion();
    old != new
        && (old.light_dampening() != new.light_dampening()
            || old.light_emission() != new.light_emission()
            || shape(old)
            || shape(new))
}

/// `shouldChangedStateKeepBlockEntity`: a chest or a copper golem statue that oxidizes or gets
/// waxed stays the same (`CopperChestBlock`, `CopperGolemStatueBlock`).
fn keeps_block_entity(old: Block, new: Block) -> bool {
    let blocks = synced::TAGS
        .iter()
        .find(|t| t.registry == Block::REGISTRY.name);
    let tags = blocks.map_or(&[][..], |t| t.tags);
    ["minecraft:copper_chests", "minecraft:copper_golem_statues"]
        .iter()
        .any(|&name| {
            let tag = tags.iter().find(|tag| tag.0 == name);
            tag.is_some_and(|tag| tag.1.contains(&old.id()) && tag.1.contains(&new.id()))
        })
}

/// Whether two layers hold the same levels.
fn same_levels(a: &SectionLight, b: &SectionLight) -> bool {
    use SectionLight::{Absent, Data, Uniform, Waiting};
    match (a, b) {
        (Absent, Absent) => true,
        (Uniform(a), Uniform(b)) => a == b,
        (Data(a) | Waiting(a), Data(b) | Waiting(b)) => a == b,
        (Uniform(level), Data(data) | Waiting(data))
        | (Data(data) | Waiting(data), Uniform(level)) => data.iter().all(|&b| b == level * 0x11),
        _ => false,
    }
}

/// Whether an entry of `block_entities` is at this position of the chunk
/// (`BlockEntity.getPosFromTag`, which brings `x` and `z` into the chunk).
fn is_at(entity: &Tag, x: i32, y: i32, z: i32) -> bool {
    let Tag::Compound(entity) = entity else {
        return false;
    };
    let get = |key| number(entity.get(key)).unwrap_or(0) as i32;
    (get("x") & 15, get("y"), get("z") & 15) == (x & 15, y, z & 15)
}

/// `PalettedContainer.pack`, then its codec.
fn packed<const LEN: usize, const MIN: u8, const MAX: u8>(
    container: &Container<LEN, MIN, MAX>,
    entry: impl Fn(u16) -> Tag,
) -> Tag {
    let (palette, words) = container.to_packed();
    let mut tag = Compound::new();
    let palette = palette.into_iter().map(entry).collect();
    tag.insert("palette", Tag::List(palette));
    if !words.is_empty() {
        let words = words.into_iter().map(u64::cast_signed).collect();
        tag.insert("data", Tag::LongArray(words));
    }
    Tag::Compound(tag)
}

/// `BlockState.CODEC`: the name alone for the default state.
pub(super) fn block_entry(id: u16) -> Tag {
    let state = BlockState::from_id(id).expect("state of a section");
    let name = Tag::String(state.block().name().into());
    if state == state.block().default_state() {
        return name;
    }
    let mut properties = Compound::new();
    for (key, value) in state.properties() {
        properties.insert(key, Tag::String(value.into()));
    }
    let mut entry = Compound::new();
    entry.insert("id", name);
    entry.insert("properties", Tag::Compound(properties));
    Tag::Compound(entry)
}

/// `SavedTick` as the files hold it.
fn saved_tick<T>(name: &str, tick: &SavedTick<T>) -> Tag {
    let mut tag = Compound::new();
    tag.insert("i", Tag::String(name.into()));
    for (key, value) in ["x", "y", "z"].into_iter().zip(tick.pos) {
        tag.insert(key, Tag::Int(value));
    }
    tag.insert("t", Tag::Int(tick.delay));
    tag.insert("p", Tag::Int(tick.priority.into()));
    Tag::Compound(tag)
}

impl SavedChunk {
    /// A finished chunk that comes from no file.
    ///
    /// # Panics
    ///
    /// If the light does not have two more sections than the chunk.
    #[must_use]
    pub fn new(chunk: Chunk, light: ChunkLight) -> Self {
        let count = chunk.sections().len();
        assert!(light.sky.len() == count + 2 && light.block.len() == count + 2);
        Self {
            misplaced: None,
            block_ticks: Arc::default(),
            fluid_ticks: Arc::default(),
            kept: kept(&Compound::new(), count, true).expect("empty root"),
            chunk,
            light,
            status: ChunkStatus::FULL,
            last_update: 0,
            inhabited_time: 0,
            light_correct: true,
            noise_biomes: Vec::new(),
            preserved: Vec::new(),
            modified: false,
            relight: false,
            finished: false,
        }
    }

    /// A generated chunk which comes from no file and stopped at `terrain`.
    ///
    /// # Panics
    ///
    /// Like [`Self::new`].
    #[must_use]
    pub fn unfinished(chunk: Chunk, light: ChunkLight, unfinished: &Unfinished) -> Self {
        let mut saved = Self::new(chunk, light);
        saved.stop_at_terrain(unfinished);
        if !unfinished.structures.is_empty() {
            let structures = Tag::Compound(unfinished.structures.clone());
            saved.kept.insert("structures", structures);
        }
        saved
    }

    /// The status is `terrain`: vanilla goes on with the features, and no light holds yet.
    fn stop_at_terrain(&mut self, unfinished: &Unfinished) {
        self.status = ChunkStatus::TERRAIN;
        self.light_correct = false;
        self.noise_biomes.clone_from(&unfinished.noise_biomes);
        let lists = unfinished.post_processing.iter();
        let lists = lists.map(|list| Tag::List(list.iter().map(|&p| Tag::Short(p)).collect()));
        self.kept
            .insert("PostProcessing", Tag::List(lists.collect()));
    }

    /// Gives this unfinished chunk the `_WG` heightmaps which vanilla keeps from `terrain`
    /// on, here those of its blocks. Only the generation of features calls it: a chunk at
    /// `terrain` without them is one a player may have had, and is never decorated.
    pub fn keep_generation_heightmaps(&mut self) {
        let chunk = &self.chunk;
        let fresh = Chunk::new(chunk.pos(), chunk.min_y(), chunk.sections().to_vec());
        let mut maps = compound(&self.kept, "Heightmaps")
            .cloned()
            .unwrap_or_default();
        for (name, kind) in WORLDGEN_HEIGHTMAPS {
            let words = fresh
                .heightmap(kind)
                .words()
                .iter()
                .map(|&w| w.cast_signed());
            maps.insert(name, Tag::LongArray(words.collect()));
        }
        self.kept.insert("Heightmaps", Tag::Compound(maps));
    }

    /// Whether this chunk has blocks which are not to be generated over, whatever its status
    /// says. Vanilla's upgrade of an older world leaves whole chunks at `empty` or
    /// `noise_biomes` (`MoveNoiseBiomesFix`), with the status they had in `retrogen`.
    #[must_use]
    pub fn holds_terrain(&self) -> bool {
        // `ChunkAccess.getHighestGeneratedStatus`.
        let retrogen = compound(&self.kept, "retrogen").and_then(|retrogen| {
            let Some(Tag::String(target)) = retrogen.get("target_status") else {
                return None;
            };
            ChunkStatus::from_name(&full_name(&target.to_string_lossy()))
        });
        let reached = |status| status >= ChunkStatus::TERRAIN;
        let air = Block::AIR.default_state();
        let holds_a_block = |section: &Arc<crate::section::Section>| {
            let palette = section.blocks().to_packed().0;
            palette.iter().any(|&state| state != air.id())
        };
        reached(self.status)
            || retrogen.is_some_and(reached)
            || self.chunk.sections().iter().any(holds_a_block)
            // Unknown blocks show as air.
            || self.preserved.iter().any(|p| p.blocks.is_some())
    }

    /// If [`Self::finish`] replaced the blocks: the file is to be copied before being rewritten.
    #[must_use]
    pub fn replaces_blocks(&self) -> bool {
        self.finished
    }

    /// Finishes a chunk saved unfinished with this terrain: its other keys are kept, except those
    /// that describe the replaced blocks.
    ///
    /// # Panics
    ///
    /// If the light does not have two more sections than the chunk.
    pub fn finish(&mut self, chunk: Chunk, light: ChunkLight, unfinished: Option<&Unfinished>) {
        let count = chunk.sections().len();
        assert!(light.sky.len() == count + 2 && light.block.len() == count + 2);
        self.chunk = chunk;
        self.light = light;
        self.status = ChunkStatus::FULL;
        // The given light is not computed from these blocks: whoever loads the file computes it.
        self.light_correct = false;
        self.noise_biomes = Vec::new();
        let mut others = Compound::new();
        for (key, value) in self.kept.iter() {
            if !OF_THE_TERRAIN.iter().any(|&k| *key == *k) {
                others.insert(key.clone(), value.clone());
            }
        }
        // The replaced blocks and biomes take with them what was kept of them.
        let world = self.chunk.min_y() >> 4..(self.chunk.min_y() >> 4) + count as i32;
        for preserved in &mut self.preserved {
            if world.contains(&preserved.y) {
                preserved.blocks = None;
                preserved.tag = rest(&preserved.tag, &["biomes", "noise_biomes"]);
            }
        }
        self.preserved
            .retain(|p| p.blocks.is_some() || !p.tag.is_empty());
        self.block_ticks = Arc::default();
        self.fluid_ticks = Arc::default();
        // With, for these keys, what vanilla writes when they are missing.
        self.kept = kept(&others, count, true).expect("without PostProcessing");
        self.finished = true;
        if let Some(unfinished) = unfinished {
            self.stop_at_terrain(unfinished);
        }
    }

    /// Whether [`Self::light`] is that of the blocks (`isLightOn`).
    #[must_use]
    pub fn light_is_correct(&self) -> bool {
        self.light_correct && !self.relight
    }

    /// Whether [`Self::light`] holds the levels of `light`.
    #[must_use]
    pub fn has_levels_of(&self, light: &ChunkLight) -> bool {
        let same = |a: &[SectionLight], b: &[SectionLight]| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_levels(a, b))
        };
        same(&self.light.sky, &light.sky) && same(&self.light.block, &light.block)
    }

    /// Takes `light`, computed from these blocks and the world around them: it is written with
    /// `isLightOn`. Nothing before `initialize_light`, where vanilla has no light yet and
    /// would not compute it if the file said it was right.
    pub fn set_light(&mut self, light: &ChunkLight) {
        if self.status < ChunkStatus::INITIALIZE_LIGHT {
            return;
        }
        self.light = light.clone();
        self.light_correct = true;
        self.relight = false;
    }

    /// The light no longer is that of the world around: neither it nor `isLightOn` is written.
    pub fn drop_light(&mut self) {
        self.relight = true;
    }

    /// Places a block and returns the old one, or `None` if nothing changes ([`Chunk::set_block`]).
    ///
    /// What this change makes wrong is immediately marked or removed: the light read, and the block
    /// entity of a replaced block (`LevelChunk.setBlockState`). The block entity of a new block is
    /// added to `kept["block_entities"]` after this call.
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, state: BlockState) -> Option<BlockState> {
        let old = self.chunk.set_block(x, y, z, state)?;
        self.modified = true;
        self.changed_in_play();
        self.relight |= changes_light(old, state);
        // Under an unknown block, air here, a block entity may remain.
        let section = self.preserved.iter_mut().find(|p| p.y == y >> 4);
        let palette = section.and_then(|p| p.blocks.as_mut());
        let inexact = palette.is_some();
        if let Some(palette) = palette {
            palette.set(x, y, z, state);
        }
        // Vanilla only tests the old block. An entry without a block with a block entity is a
        // leftover, which it already threw away at load: it goes when a block with a block entity
        // takes its place.
        if old.block() != state.block()
            && (old.block_entity() || state.block_entity() || inexact)
            && !keeps_block_entity(old.block(), state.block())
        {
            // The list is taken out then put back: copying it would copy all the inventories.
            let empty = Tag::List(Vec::new());
            if let Some(Tag::List(mut entities)) = self.kept.insert("block_entities", empty) {
                entities.retain(|e| !is_at(e, x, y, z));
                self.kept.insert("block_entities", Tag::List(entities));
            }
        }
        Some(old)
    }

    /// A block or a block entity changed by a player or the game: at `terrain`, the chunk
    /// loses its `_WG` heightmaps, so features are never run over what was done in it. The
    /// generation of features writes its blocks without going through here.
    fn changed_in_play(&mut self) {
        if self.status != ChunkStatus::TERRAIN {
            return;
        }
        if let Some(maps) = compound(&self.kept, "Heightmaps") {
            let maps = rest(maps, &WORLDGEN_HEIGHTMAPS.map(|(name, _)| name));
            self.kept.insert("Heightmaps", Tag::Compound(maps));
        }
    }

    /// The entry of `block_entities` at this position of the chunk, as the file has it: the last
    /// one, as vanilla keeps them.
    #[must_use]
    pub fn block_entity(&self, x: i32, y: i32, z: i32) -> Option<&Compound> {
        let Some(Tag::List(entities)) = self.kept.get("block_entities") else {
            return None;
        };
        match entities.iter().rfind(|entity| is_at(entity, x, y, z))? {
            Tag::Compound(entity) => Some(entity),
            _ => None,
        }
    }

    /// Puts `entity` in `block_entities`, in the place of what is at its position.
    pub fn set_block_entity(&mut self, entity: Compound) {
        self.changed_in_play();
        let get = |key| number(entity.get(key)).unwrap_or(0) as i32;
        let (x, y, z) = (get("x"), get("y"), get("z"));
        let empty = Tag::List(Vec::new());
        // Taken out then put back, not to copy all the inventories.
        let mut entities = match self.kept.insert("block_entities", empty) {
            Some(Tag::List(entities)) => entities,
            _ => Vec::new(),
        };
        entities.retain(|e| !is_at(e, x, y, z));
        entities.push(Tag::Compound(entity));
        self.kept.insert("block_entities", Tag::List(entities));
    }

    /// Changes the entries at the positions of `at`, in one pass over `block_entities` and each
    /// in its place: `change` gets the one [`Self::block_entity`] gives. A position without one
    /// gets what `new` makes of it, at the end.
    pub fn change_block_entities<T>(
        &mut self,
        at: &[([i32; 3], T)],
        new: impl Fn([i32; 3]) -> Compound,
        change: impl Fn(&mut Compound, &T),
    ) {
        if !at.is_empty() {
            self.changed_in_play();
        }
        let local = |[x, y, z]: [i32; 3]| [x & 15, y, z & 15];
        let mut left: HashMap<[i32; 3], usize> = at
            .iter()
            .enumerate()
            .map(|(index, &(pos, _))| (local(pos), index))
            .collect();
        let empty = Tag::List(Vec::new());
        let mut entities = match self.kept.insert("block_entities", empty) {
            Some(Tag::List(entities)) => entities,
            _ => Vec::new(),
        };
        for entity in entities.iter_mut().rev() {
            let Tag::Compound(entity) = entity else {
                continue;
            };
            let get = |key| number(entity.get(key)).unwrap_or(0) as i32;
            if let Some(index) = left.remove(&local([get("x"), get("y"), get("z")])) {
                change(entity, &at[index].1);
            }
        }
        let mut left: Vec<usize> = left.into_values().collect();
        left.sort_unstable();
        for (pos, value) in left.into_iter().map(|index| &at[index]) {
            let mut entity = new(*pos);
            change(&mut entity, value);
            entities.push(Tag::Compound(entity));
        }
        self.kept.insert("block_entities", Tag::List(entities));
    }

    /// The positions of `block_entities`, `x` and `z` within the chunk.
    pub fn block_entity_positions(&self) -> impl Iterator<Item = [i32; 3]> {
        let entities = match self.kept.get("block_entities") {
            Some(Tag::List(entities)) => entities.as_slice(),
            _ => &[],
        };
        entities.iter().filter_map(|entity| {
            let Tag::Compound(entity) = entity else {
                return None;
            };
            let get = |key| number(entity.get(key)).unwrap_or(0) as i32;
            Some([get("x") & 15, get("y"), get("z") & 15])
        })
    }

    fn heightmaps(&self) -> Compound {
        let saved = compound(&self.kept, "Heightmaps");
        let saved = |name| match saved?.get(name)? {
            Tag::LongArray(words) => Some(words),
            _ => None,
        };
        let words = |chunk: &Chunk, kind| {
            let words = chunk.heightmap(kind).words().iter();
            Tag::LongArray(words.map(|&w| w.cast_signed()).collect())
        };
        // Before `terrain`, vanilla only holds the generation heightmaps.
        let early = self.status < ChunkStatus::TERRAIN;
        // Heightmaps of an unknown name are taken back; the others are rebuilt below.
        let generation = WORLDGEN_HEIGHTMAPS.map(|(name, _)| name);
        let ours = [&HEIGHTMAPS[..], &generation].concat();
        let kept = compound(&self.kept, "Heightmaps");
        let mut maps = kept.map_or_else(Compound::new, |maps| rest(maps, &ours));
        for (kind, name) in HeightmapType::ALL.into_iter().zip(HEIGHTMAPS) {
            if !early || saved(name).is_some() {
                maps.insert(name, words(&self.chunk, kind));
            }
        }
        let mut fresh = None;
        for (name, kind) in WORLDGEN_HEIGHTMAPS {
            let length = self.chunk.heightmap(kind).words().len();
            let saved = saved(name);
            match saved {
                Some(words) if words.len() == length && !(early && self.modified) => {
                    maps.insert(name, Tag::LongArray(words.clone()));
                }
                None if !early => {}
                _ => {
                    let chunk = fresh.get_or_insert_with(|| {
                        let sections = self.chunk.sections().to_vec();
                        Chunk::new(self.chunk.pos(), self.chunk.min_y(), sections)
                    });
                    maps.insert(name, words(chunk, kind));
                }
            }
        }
        maps
    }

    /// The NBT of the region file (`SerializableChunkData.write`).
    ///
    /// After a [`Self::set_block`] that changes lighting, neither the light nor `isLightOn` is
    /// written, so that vanilla recomputes it.
    ///
    /// # Panics
    ///
    /// If `dimension` is not that of the chunk.
    #[must_use]
    pub fn write(&self, dimension: &Dimension) -> Compound {
        let count = dimension.sections();
        assert_eq!(self.chunk.sections().len(), count, "another dimension");
        let mut root = self.kept.clone();
        let ticks = self.block_ticks.iter();
        let ticks = ticks.map(|tick| saved_tick(tick.kind.name(), tick));
        root.insert("block_ticks", Tag::List(ticks.collect()));
        let ticks = self.fluid_ticks.iter();
        let ticks = ticks.map(|tick| saved_tick(tick.kind.name(), tick));
        root.insert("fluid_ticks", Tag::List(ticks.collect()));
        if root.get("PostProcessing").is_none() {
            let empty = (0..count).map(|_| Tag::List(Vec::new()));
            root.insert("PostProcessing", Tag::List(empty.collect()));
        }
        let pos = self.chunk.pos();
        let min_section = dimension.min_y >> 4;
        root.insert("DataVersion", Tag::Int(DATA_VERSION));
        root.insert("xPos", Tag::Int(pos.x));
        root.insert("yPos", Tag::Int(min_section));
        root.insert("zPos", Tag::Int(pos.z));
        root.insert("LastUpdate", Tag::Long(self.last_update));
        root.insert("InhabitedTime", Tag::Long(self.inhabited_time));
        root.insert("status", Tag::String(self.status.name().into()));
        if self.light_correct && !self.relight {
            root.insert("isLightOn", Tag::Byte(1));
        }

        let biome = |id: u16| Tag::String(dimension.biomes.entries[usize::from(id)].into());
        let mut sections = Vec::new();
        for i in 0..count + 2 {
            let y = min_section - 1 + i as i32;
            let mut tag = Compound::new();
            let inner = i.checked_sub(1).filter(|&s| s < count);
            if let Some(s) = inner {
                let section = &self.chunk.sections()[s];
                tag.insert("block_states", packed(section.blocks(), block_entry));
                tag.insert("biomes", packed(section.biomes(), biome));
                if let Some(noise) = self.noise_biomes.get(s)
                    && self.status != ChunkStatus::FULL
                {
                    tag.insert("noise_biomes", packed(noise, biome));
                }
            }
            for (key, light) in [
                ("BlockLight", &self.light.block[i]),
                ("SkyLight", &self.light.sky[i]),
            ] {
                let bytes = match light {
                    _ if self.relight => continue,
                    // A present layer is written, even at 0: omitted, it would be recreated on read
                    // back by copying the one above.
                    SectionLight::Absent => continue,
                    SectionLight::Uniform(level) => vec![(level * 0x11).cast_signed(); 2048],
                    SectionLight::Data(data) | SectionLight::Waiting(data) => {
                        data.iter().map(|b| b.cast_signed()).collect()
                    }
                };
                tag.insert(key, Tag::ByteArray(bytes));
            }
            for preserved in self.preserved.iter().filter(|p| p.y == y) {
                if let Some(palette) = &preserved.blocks {
                    tag.insert("block_states", palette.write());
                }
                for (key, value) in preserved.tag.iter() {
                    tag.insert(key.clone(), value.clone());
                }
            }
            if !tag.is_empty() {
                tag.insert("Y", Tag::Byte(y as i8));
                sections.push(Tag::Compound(tag));
            }
        }
        let written = min_section - 1..=min_section + count as i32;
        let outside = self.preserved.iter().filter(|p| !written.contains(&p.y));
        sections.extend(outside.map(|p| Tag::Compound(p.tag.clone())));
        root.insert("sections", Tag::List(sections));

        root.insert("Heightmaps", Tag::Compound(self.heightmaps()));
        root
    }
}
