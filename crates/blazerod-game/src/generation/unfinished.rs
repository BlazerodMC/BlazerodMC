//! An unfinished chunk as the [`Scheduler`](super::schedule::Scheduler) holds it: its
//! saved form, which the features get as a `ProtoChunk` and give back.

use std::collections::{BTreeSet, HashMap};
use std::hash::Hash;
use std::sync::Arc;

use blazerod_data::{Block, ChunkStatus};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::saved_chunk::SavedChunk;
use blazerod_world::ticks::SavedTick;
use blazerod_worldgen::region::ProtoChunk;

use crate::{block_entity, container, sign};

/// Whether the features of a saved chunk have been run, and whether what decorations of
/// its neighbours write in it is not to be kept: it has its light, which vanilla only
/// computes once all neighbours are decorated, or holds blocks which the features cannot
/// be run on.
#[must_use]
pub fn stage(saved: &SavedChunk) -> (bool, bool) {
    // Blocks without the status of terrain (`retrogen`), or unknown ones.
    let foreign = saved.has_unknown_blocks()
        || saved.status < ChunkStatus::TERRAIN && saved.holds_terrain()
        // Vanilla keeps those of the generation from `terrain` on: a chunk without them
        // was saved by this server's own save path, maybe with what a player built, and
        // stays as it is.
        || saved.status == ChunkStatus::TERRAIN && !saved.has_generation_heightmaps();
    let decorated = saved.status >= ChunkStatus::FEATURES || foreign;
    (decorated, foreign || saved.status >= ChunkStatus::LIGHT)
}

/// The chunk as features see it.
#[must_use]
pub fn proto(saved: &SavedChunk) -> ProtoChunk {
    let chunk = saved.chunk();
    let pos = chunk.pos();
    let block_entities: BTreeSet<_> = saved
        .block_entity_positions()
        .map(|[x, y, z]| [pos.x * 16 + x, y, pos.z * 16 + z])
        .collect();
    let block_ticks = saved.block_ticks().iter();
    let fluid_ticks = saved.fluid_ticks().iter();
    ProtoChunk::resume(
        chunk.clone(),
        saved.generation_heightmaps(),
        saved.post_processing(),
        block_entities,
        block_ticks.map(|tick| (tick.pos, tick.kind)).collect(),
        fluid_ticks.map(|tick| (tick.pos, tick.kind)).collect(),
    )
}

/// Puts back what the features made of it.
pub fn keep(saved: &mut SavedChunk, proto: ProtoChunk, decorated: bool) {
    let post_processing = proto.post_processing.clone();
    let block_entities = proto.block_entities.clone();
    if let Some(ticks) = merged_ticks(saved.block_ticks(), &proto.block_ticks) {
        saved.set_block_ticks(ticks);
    }
    if let Some(ticks) = merged_ticks(saved.fluid_ticks(), &proto.fluid_ticks) {
        saved.set_fluid_ticks(ticks);
    }
    let new = proto.new_block_entities.clone();
    let bees = proto.bees.clone();
    let loot = proto.loot.clone();
    let spawners = proto.spawners.clone();
    let data = proto.block_data.clone();
    let carts = proto.minecarts.clone();
    let entities = proto.entities.clone();
    let (chunk, terrain) = proto.into_chunk();
    saved.take_generated(
        chunk,
        &terrain,
        &post_processing,
        &block_entities,
        &new,
        decorated,
    );
    saved.keep_bees(&bees);
    saved.keep_spawners(&spawners);
    // Ours, extracted from vanilla's templates: far under the quota of a file.
    let data = data.iter().filter_map(|(&pos, held)| {
        let (held, _) = blazerod_nbt::read_named(held, 1 << 20).ok()?;
        Some((pos, held))
    });
    saved.keep_block_data(data);
    saved.keep_chest_minecarts(
        carts
            .iter()
            .map(|(pos, loot)| (*pos, loot.table, loot.seed)),
    );
    saved.keep_entities(entities);
    saved.keep_loot(loot.iter().map(|(&pos, loot)| (pos, loot.table, loot.seed)));
    // A chunk whose features have run is not held as a proto chunk again: what its file
    // says is what vanilla loads, and a `DUMMY` with items in it would lose them there.
    if saved.status >= ChunkStatus::FEATURES {
        saved.replace_dummies(new_entry);
    }
}

/// The entry of a new block entity of `block` as vanilla saves it: with its components,
/// which are none, a campfire with the times of what cooks on it, and sculk with what it
/// has heard and holds, which is nothing.
fn new_entry(block: Block, pos: [i32; 3]) -> Option<Compound> {
    let mut entry = fresh_entry(block, pos)?;
    entry.insert("components", Tag::Compound(Compound::new()));
    if entry.get("id") == Some(&Tag::String("minecraft:campfire".into())) {
        for key in ["CookingTimes", "CookingTotalTimes"] {
            entry.insert(key, Tag::IntArray(vec![0; 4]));
        }
    }
    add_sculk(&mut entry);
    Some(entry)
}

/// `saveAdditional` of the three sculk block entities.
fn add_sculk(entry: &mut Compound) {
    let Some(Tag::String(id)) = entry.get("id") else {
        return;
    };
    let mut listener = Compound::new();
    let mut selector = Compound::new();
    selector.insert("tick", Tag::Long(-1));
    listener.insert("selector", Tag::Compound(selector));
    listener.insert("event_delay", Tag::Int(0));
    match id.to_string_lossy().as_str() {
        "minecraft:sculk_catalyst" => {
            entry.insert("cursors", Tag::List(Vec::new()));
        }
        "minecraft:sculk_sensor" => {
            entry.insert("last_vibration_frequency", Tag::Int(0));
            entry.insert("listener", Tag::Compound(listener));
        }
        "minecraft:sculk_shrieker" => {
            entry.insert("warning_level", Tag::Int(0));
            entry.insert("listener", Tag::Compound(listener));
        }
        _ => {}
    }
}

/// `EntityBlock.newBlockEntity`.
fn fresh_entry(block: Block, pos: [i32; 3]) -> Option<Compound> {
    if let Some(kind) = container::held_kind(block) {
        return Some(container::entity(kind, pos));
    }
    if let Some(kind) = block_entity::kind(block) {
        return Some(block_entity::entity(kind, pos));
    }
    Some(sign::entity(sign::kind(block)?, pos))
}

/// The ticks asked for, if they are not those `held`: those of the file keep their delay
/// and priority, the others have vanilla's for an unfinished chunk (`ProtoChunkTicks`).
fn merged_ticks<T: Copy + Eq + Hash>(
    held: &[SavedTick<T>],
    asked: &[([i32; 3], T)],
) -> Option<Arc<[SavedTick<T>]>> {
    // By place and kind: a file may list any number of them. The first one wins.
    let by_place = held.iter().rev().map(|tick| ((tick.pos, tick.kind), *tick));
    let by_place: HashMap<_, _> = by_place.collect();
    let tick = |&(pos, kind): &([i32; 3], T)| {
        let same = by_place.get(&(pos, kind));
        same.copied().unwrap_or(SavedTick {
            kind,
            pos,
            delay: 0,
            priority: 0,
        })
    };
    let ticks: Vec<_> = asked.iter().map(tick).collect();
    (ticks != held).then(|| ticks.into())
}

#[cfg(test)]
mod tests;
