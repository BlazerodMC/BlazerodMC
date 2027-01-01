//! What the features read and write of an unfinished chunk (`ProtoChunk`), taken from a
//! saved chunk and put back into it.

use std::collections::{BTreeMap, BTreeSet};

use blazerod_data::{Block, ChunkStatus};
use blazerod_nbt::{Compound, Tag};

use super::{BlockEntities, SavedChunk, compound, list, local, number, write::WORLDGEN_HEIGHTMAPS};
use crate::{chunk::Chunk, heightmap::Heightmap};

impl SavedChunk {
    /// Whether it has a `_WG` heightmap, as a chunk which was saved after its terrain.
    #[must_use]
    pub fn has_generation_heightmaps(&self) -> bool {
        let saved = compound(&self.kept, "Heightmaps");
        saved.is_some_and(|maps| {
            WORLDGEN_HEIGHTMAPS
                .iter()
                .any(|(name, _)| maps.get(name).is_some())
        })
    }

    /// The `_WG` heightmaps: those of the file, or of the blocks where it has none.
    #[must_use]
    pub fn generation_heightmaps(&self) -> [Heightmap; 2] {
        let saved = compound(&self.kept, "Heightmaps");
        let chunk = self.chunk();
        let fresh = Chunk::new(chunk.pos(), chunk.min_y(), chunk.sections().to_vec());
        WORLDGEN_HEIGHTMAPS.map(|(name, kind)| {
            let mut map = fresh.heightmap(kind).clone();
            if let Some(Tag::LongArray(words)) = saved.and_then(|maps| maps.get(name)) {
                // Left as computed if of another length.
                map.load(words);
            }
            map
        })
    }

    /// The blocks to update once the chunk is full, section by section from the bottom.
    #[must_use]
    pub fn post_processing(&self) -> Vec<[i32; 3]> {
        let pos = self.chunk().pos();
        let lists = list(&self.kept, "PostProcessing").iter();
        let mut marks = Vec::new();
        for (section, offsets) in lists.enumerate() {
            let Tag::List(offsets) = offsets else {
                continue;
            };
            let bottom = self.chunk().min_y() + section as i32 * 16;
            for offset in offsets {
                // `ProtoChunk.unpackOffsetCoordinates`.
                let packed = number(Some(offset)).unwrap_or(0) as i32;
                marks.push([
                    pos.x.wrapping_mul(16) + (packed & 15),
                    bottom + (packed >> 4 & 15),
                    pos.z.wrapping_mul(16) + (packed >> 8 & 15),
                ]);
            }
        }
        marks
    }

    /// Whether there is any of [`Self::post_processing`], without listing them.
    #[must_use]
    pub fn awaits_post_processing(&self) -> bool {
        let lists = list(&self.kept, "PostProcessing").iter();
        lists
            .into_iter()
            .any(|offsets| matches!(offsets, Tag::List(o) if !o.is_empty()))
    }

    /// The first `most` of [`Self::post_processing`], which are then forgotten: they have
    /// had their updates. The others stay in the file, in their order.
    pub fn take_post_processing(&mut self, most: usize) -> Vec<[i32; 3]> {
        let mut marks = self.post_processing();
        marks.truncate(most);
        if let Some(Tag::List(lists)) = self.kept.get_mut("PostProcessing") {
            let mut left = marks.len();
            for offsets in lists {
                if let Tag::List(offsets) = offsets {
                    let taken = left.min(offsets.len());
                    offsets.drain(..taken);
                    left -= taken;
                }
            }
        }
        marks
    }

    /// Takes back what decorations made of this unfinished chunk: its blocks, its marks
    /// in the order they were made, the positions of its block entities, those of them
    /// which the decorations wrote,
    /// and the `_WG` heightmaps it keeps. `decorated`: its own features have been run,
    /// which vanilla goes on from at `features`. A mark outside the chunk is left out.
    ///
    /// # Panics
    ///
    /// If `chunk` has not the place and height of this one.
    pub fn take_generated(
        &mut self,
        chunk: Chunk,
        terrain: &[Heightmap; 2],
        post_processing: &[[i32; 3]],
        block_entities: &BTreeSet<[i32; 3]>,
        new_block_entities: &BTreeSet<[i32; 3]>,
        decorated: bool,
    ) {
        let (pos, min_y) = (self.chunk.pos(), self.chunk.min_y());
        let count = self.chunk.sections().len();
        assert!(chunk.pos() == pos && chunk.min_y() == min_y && chunk.sections().len() == count);
        let changed = chunk
            .sections()
            .iter()
            .zip(self.chunk.sections())
            .any(|(new, old)| !std::sync::Arc::ptr_eq(new, old));
        self.chunk = chunk;
        if changed {
            self.modified = true;
            self.light_correct = false;
            self.relight = true;
        }
        if decorated && self.status < ChunkStatus::FEATURES {
            self.status = ChunkStatus::FEATURES;
            // `dropNoiseBiomes`.
            self.noise_biomes = Vec::new();
        }

        let mut maps = compound(&self.kept, "Heightmaps")
            .cloned()
            .unwrap_or_default();
        for ((name, _), map) in WORLDGEN_HEIGHTMAPS.into_iter().zip(terrain) {
            let words = map.words().iter().map(|&w| w.cast_signed());
            maps.insert(name, Tag::LongArray(words.collect()));
        }
        self.kept.insert("Heightmaps", Tag::Compound(maps));

        let mut lists = vec![Vec::new(); count];
        for &[x, y, z] in post_processing {
            let section = usize::try_from((y - min_y) >> 4).ok();
            if (x >> 4, z >> 4) == (pos.x, pos.z)
                && let Some(list) = section.and_then(|s| lists.get_mut(s))
            {
                // `ProtoChunk.packOffsetCoordinates`.
                list.push(Tag::Short((x & 15 | (y & 15) << 4 | (z & 15) << 8) as i16));
            }
        }
        let lists = lists.into_iter().map(Tag::List).collect();
        self.kept.insert("PostProcessing", Tag::List(lists));

        self.keep_block_entities(block_entities, new_block_entities);
    }

    /// Its `structures`: the starts and references of the chunk.
    #[must_use]
    pub fn structures(&self) -> Option<&Compound> {
        compound(&self.kept, "structures")
    }

    /// Replaces them, for a start which has changed.
    pub fn set_structures(&mut self, structures: Compound) {
        self.kept.insert("structures", Tag::Compound(structures));
        self.modified = true;
    }

    /// Fills the entries of the block entities which templates gave data to hold, once
    /// [`Self::take_generated`] has placed them: by position, what each holds.
    pub fn keep_block_data(&mut self, data: impl IntoIterator<Item = ([i32; 3], Compound)>) {
        let mut by_place: BTreeMap<_, _> = data
            .into_iter()
            .map(|(pos, held)| (local(pos), held))
            .collect();
        if by_place.is_empty() {
            return;
        }
        for entity in self.block_entities.iter_mut() {
            let at = ["x", "y", "z"].map(|key| number(entity.get(key)).unwrap_or(0) as i32);
            let Some(mut filled) = by_place.remove(&local(at)) else {
                continue;
            };
            for (key, value) in ["x", "y", "z"].into_iter().zip(at) {
                filled.insert(key, Tag::Int(value));
            }
            add_components(&mut filled);
            *entity = filled;
            self.modified = true;
        }
    }

    /// Gives the containers and suspicious blocks which decorations wrote their loot table
    /// and its seed, once [`Self::take_generated`] has placed their entries and
    /// [`Self::keep_block_data`] what they hold besides: by position, the table and the
    /// seed. The loot is rolled when first opened or brushed.
    pub fn keep_loot<'a>(&mut self, loot: impl IntoIterator<Item = ([i32; 3], &'a str, i64)>) {
        let by_place: BTreeMap<_, _> = loot
            .into_iter()
            .map(|(pos, table, seed)| (local(pos), (table, seed)))
            .collect();
        if by_place.is_empty() {
            return;
        }
        for entity in self.block_entities.iter_mut() {
            let [x, y, z] = ["x", "y", "z"].map(|key| number(entity.get(key)).unwrap_or(0) as i32);
            let at = local([x, y, z]);
            let Some(&(table, seed)) = by_place.get(&at) else {
                continue;
            };
            let block = self.chunk.block(x, y, z).block();
            let Some(id) = entity_of_loot(block) else {
                continue;
            };
            // What the template gave it to hold stays, as the sherds of a pot.
            let held = entity.get("id") == Some(&Tag::String(id.into()));
            let mut filled = if held {
                entity.clone()
            } else {
                Compound::new()
            };
            filled.insert("x", Tag::Int(x));
            filled.insert("y", Tag::Int(y));
            filled.insert("z", Tag::Int(z));
            filled.insert("id", Tag::String(id.into()));
            filled.insert("LootTable", Tag::String(table.into()));
            // `RandomizableContainer.trySaveLootTable` leaves a seed of 0 out.
            if seed != 0 {
                filled.insert("LootTableSeed", Tag::Long(seed));
            }
            add_components(&mut filled);
            *entity = filled;
            self.modified = true;
        }
    }

    /// Makes the entries of the spawners which decorations set, once
    /// [`Self::take_generated`] has placed them: `spawners` gives, by position, what
    /// each spawns. The entry is that of a new `SpawnerBlockEntity` with its entity.
    pub fn keep_spawners(&mut self, spawners: &BTreeMap<[i32; 3], &str>) {
        if spawners.is_empty() {
            return;
        }
        let by_place: BTreeMap<_, _> = spawners.iter().map(|(&p, &e)| (local(p), e)).collect();
        for entity in self.block_entities.iter_mut() {
            let at = ["x", "y", "z"].map(|key| number(entity.get(key)).unwrap_or(0) as i32);
            if let Some(spawned) = by_place.get(&local(at)) {
                *entity = spawner(at, spawned);
                self.modified = true;
            }
        }
    }

    /// Adds the minecarts with a chest which decorations put in this chunk: each at the
    /// middle of a block, with its loot table and seed. An unfinished chunk holds its
    /// entities, as vanilla's does: they enter the world when it is made full.
    pub fn keep_chest_minecarts<'a>(
        &mut self,
        carts: impl IntoIterator<Item = ([i32; 3], &'a str, i64)>,
    ) {
        let carts = carts.into_iter();
        self.keep_entities(carts.map(|(pos, table, seed)| chest_minecart(pos, table, seed)));
    }

    /// Adds the entities which decorations made for this chunk, as saved.
    pub fn keep_entities(&mut self, made: impl IntoIterator<Item = Compound>) {
        let mut made = made.into_iter().peekable();
        if made.peek().is_none() {
            return;
        }
        let empty = Tag::List(Vec::new());
        let mut entities = match self.kept.insert("entities", empty) {
            Some(Tag::List(entities)) => entities,
            _ => Vec::new(),
        };
        entities.extend(made.map(Tag::Compound));
        self.kept.insert("entities", Tag::List(entities));
        self.modified = true;
    }

    /// Makes the entries of the nests which decorations filled, once
    /// [`Self::take_generated`] has placed them: `bees` gives, by position, how long
    /// each occupant has been inside. The entry is that of `BeehiveBlockEntity`.
    pub fn keep_bees(&mut self, bees: &BTreeMap<[i32; 3], Vec<i32>>) {
        if bees.is_empty() {
            return;
        }
        let by_place: BTreeMap<_, _> = bees.iter().map(|(&pos, t)| (local(pos), t)).collect();
        for entity in self.block_entities.iter_mut() {
            let at = ["x", "y", "z"].map(|key| number(entity.get(key)).unwrap_or(0) as i32);
            if let Some(ticks) = by_place.get(&local(at)) {
                *entity = bee_nest(at, ticks);
                self.modified = true;
            }
        }
    }

    /// Makes the entry of each `DUMMY` from its block, as vanilla does when it loads a
    /// full chunk (`promotePendingBlockEntity`): `make` answers for the block at a
    /// position, and one it has none for stays as it is.
    pub fn replace_dummies(&mut self, make: impl Fn(Block, [i32; 3]) -> Option<Compound>) {
        let pos = self.chunk.pos();
        let dummy = Tag::String("DUMMY".into());
        let waiting = self.block_entity_positions().filter_map(|[x, y, z]| {
            let at = [pos.x * 16 + x, y, pos.z * 16 + z];
            let [x, y, z] = at;
            let entity = self.block_entity(x, y, z)?;
            (entity.get("id") == Some(&dummy)).then_some(())?;
            Some((at, make(self.chunk.block(x, y, z).block(), at)?))
        });
        let made: Vec<_> = waiting.collect();
        if made.is_empty() {
            return;
        }
        self.change_block_entities(
            &made,
            |_| Compound::new(),
            |entity, made| {
                entity.clone_from(made);
            },
        );
    }

    /// The entries of `block_entities` for the `wanted` positions only. One at a `new`
    /// position, or missing, becomes vanilla's `DUMMY` (`WorldGenRegion.setBlock`).
    fn keep_block_entities(&mut self, wanted: &BTreeSet<[i32; 3]>, new: &BTreeSet<[i32; 3]>) {
        let pos = self.chunk.pos();
        let new: BTreeSet<_> = new.iter().map(|&at| local(at)).collect();
        let mut missing: BTreeSet<_> = wanted.iter().map(|&at| local(at)).collect();
        let mut entities = Vec::with_capacity(missing.len());
        for entity in self.block_entities.iter() {
            let get = |key| number(entity.get(key)).unwrap_or(0) as i32;
            let at = local([get("x"), get("y"), get("z")]);
            if !new.contains(&at) && missing.remove(&at) {
                entities.push(entity.clone());
            }
        }
        for [x, y, z] in missing {
            let mut entity = Compound::new();
            entity.insert("x", Tag::Int(pos.x.wrapping_mul(16) + x));
            entity.insert("y", Tag::Int(y));
            entity.insert("z", Tag::Int(pos.z.wrapping_mul(16) + z));
            entity.insert("id", Tag::String("DUMMY".into()));
            entities.push(entity);
        }
        if !entities.iter().eq(self.block_entities.iter()) {
            self.modified = true;
            self.block_entities = BlockEntities::read(entities);
        }
    }

    /// Whether a block of its file is not known, and shows as air: nothing is to be
    /// generated into it.
    #[must_use]
    pub fn has_unknown_blocks(&self) -> bool {
        self.preserved.iter().any(|p| p.blocks.is_some())
    }
}

/// The block entity of a block which holds a loot table.
fn entity_of_loot(block: Block) -> Option<&'static str> {
    let name = block.name().trim_start_matches("minecraft:");
    match block {
        Block::CHEST => Some("minecraft:chest"),
        Block::TRAPPED_CHEST => Some("minecraft:trapped_chest"),
        Block::BARREL => Some("minecraft:barrel"),
        Block::DISPENSER => Some("minecraft:dispenser"),
        Block::DROPPER => Some("minecraft:dropper"),
        Block::HOPPER => Some("minecraft:hopper"),
        Block::CRAFTER => Some("minecraft:crafter"),
        Block::DECORATED_POT => Some("minecraft:decorated_pot"),
        Block::SUSPICIOUS_SAND | Block::SUSPICIOUS_GRAVEL => Some("minecraft:brushable_block"),
        // The chests of copper are those of the block entity of chests.
        _ if name.ends_with("copper_chest") => Some("minecraft:chest"),
        _ if name.ends_with("shulker_box") => Some("minecraft:shulker_box"),
        _ => None,
    }
}

/// Vanilla saves every block entity with its components: none, unless its template gave
/// some, as the name and rarity of the ominous banner.
fn add_components(entity: &mut Compound) {
    if entity.get("components").is_none() {
        entity.insert("components", Tag::Compound(Compound::new()));
    }
}

/// The block entity of a new spawner of `spawned`.
fn spawner([x, y, z]: [i32; 3], spawned: &str) -> Compound {
    let mut entity = Compound::new();
    entity.insert("x", Tag::Int(x));
    entity.insert("y", Tag::Int(y));
    entity.insert("z", Tag::Int(z));
    entity.insert("id", Tag::String("minecraft:mob_spawner".into()));
    for (key, value) in [
        ("Delay", 20),
        ("MinSpawnDelay", 200),
        ("MaxSpawnDelay", 800),
        ("SpawnCount", 4),
        ("MaxNearbyEntities", 6),
        ("RequiredPlayerRange", 16),
        ("SpawnRange", 4),
    ] {
        entity.insert(key, Tag::Short(value));
    }
    let mut id = Compound::new();
    id.insert("id", Tag::String(spawned.into()));
    let mut data = Compound::new();
    data.insert("entity", Tag::Compound(id));
    entity.insert("SpawnData", Tag::Compound(data));
    entity.insert("SpawnPotentials", Tag::List(Vec::new()));
    entity.insert("components", Tag::Compound(Compound::new()));
    entity
}

/// A new minecart with a chest, as vanilla saves it. Its UUID is made from its loot
/// seed, so that one decorated again is the same entity.
fn chest_minecart([x, y, z]: [i32; 3], table: &str, seed: i64) -> Compound {
    let mut cart = Compound::new();
    cart.insert("id", Tag::String("minecraft:chest_minecart".into()));
    let pos = [x, y, z].map(|c| Tag::Double(f64::from(c) + 0.5));
    cart.insert("Pos", Tag::List(pos.into()));
    let zeros = |count| Tag::List(vec![Tag::Double(0.0); count]);
    cart.insert("Motion", zeros(3));
    cart.insert("Rotation", Tag::List(vec![Tag::Float(0.0); 2]));
    cart.insert("fall_distance", Tag::Double(0.0));
    cart.insert("Fire", Tag::Short(0));
    cart.insert("Air", Tag::Short(300));
    for key in ["OnGround", "Invulnerable", "FlippedRotation"] {
        cart.insert(key, Tag::Byte(0));
    }
    cart.insert("HasTicked", Tag::Byte(1));
    cart.insert("PortalCooldown", Tag::Int(0));
    // A random UUID, version 4: its bits are those of the seed and of the place.
    let [high, low] = [(seed >> 32) as i32, seed as i32];
    let uuid = [
        high,
        low & !0xf000 | 0x4000,
        x & 0x3fff_ffff | i32::MIN,
        z.wrapping_mul(31) ^ y,
    ];
    cart.insert("UUID", Tag::IntArray(uuid.into()));
    cart.insert("LootTable", Tag::String(table.into()));
    if seed != 0 {
        cart.insert("LootTableSeed", Tag::Long(seed));
    }
    cart
}

/// A nest at `at`, as vanilla saves it in an unfinished chunk (`saveWithFullMetadata`),
/// with the bees a decorator puts in it (`Occupant.create`).
/// The block entity of a bee nest whose bees have been inside for `ticks`.
pub fn bee_nest([x, y, z]: [i32; 3], ticks: &[i32]) -> Compound {
    let bee = |&ticks: &i32| {
        let mut data = Compound::new();
        data.insert("id", Tag::String("minecraft:bee".into()));
        let mut bee = Compound::new();
        bee.insert("entity_data", Tag::Compound(data));
        bee.insert("ticks_in_hive", Tag::Int(ticks));
        bee.insert("min_ticks_in_hive", Tag::Int(600));
        Tag::Compound(bee)
    };
    let mut entity = Compound::new();
    entity.insert("x", Tag::Int(x));
    entity.insert("y", Tag::Int(y));
    entity.insert("z", Tag::Int(z));
    entity.insert("id", Tag::String("minecraft:beehive".into()));
    entity.insert("bees", Tag::List(ticks.iter().map(bee).collect()));
    entity.insert("components", Tag::Compound(Compound::new()));
    entity
}
