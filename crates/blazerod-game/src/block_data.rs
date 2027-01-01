//! The data written after a block in a command (`BlockInput.place`,
//! `BlockEntity.loadWithComponents`): the entry which the block entity would save once it has
//! read it. What a type of block entity does not read is left out.

use blazerod_data::{Block, BlockEntityType};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;
use blazerod_text::Text;

use crate::brewing::Brewing;
use crate::campfire::{self, Campfire};
use crate::furnace::{Furnace, FurnaceKind};
use crate::inventory::{Slot, data_components, data_stack};
use crate::loaded_chunks::keep_song;
use crate::player::{identifier, number};
use crate::sign::{self, Sign};
use crate::spawner::Spawner;
use crate::{block_entity, container, trial_spawner, vault};

/// Why data cannot be taken: a part of it would be lost.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Unsupported;

/// The blocks whose entry this server reads, beside the containers, signs and what
/// `block_entity::kind` names with one of these.
const READ: [&str; 10] = [
    "minecraft:beehive",
    "minecraft:banner",
    "minecraft:shelf",
    "minecraft:vault",
    "minecraft:trial_spawner",
    "minecraft:mob_spawner",
    "minecraft:comparator",
    "minecraft:enchanting_table",
    "minecraft:jukebox",
    "minecraft:beacon",
];

/// The type of the block entity of `block`, whether its data is read or not.
pub(crate) fn kind_of(block: Block) -> Option<BlockEntityType> {
    container::kind(block)
        .or_else(|| sign::kind(block))
        .or_else(|| block_entity::kind(block))
}

/// `OP_ONLY_CUSTOM_DATA`: the types whose data an item brings for operators alone.
pub(crate) fn operators_only(kind: BlockEntityType) -> bool {
    [
        "minecraft:command_block",
        "minecraft:lectern",
        "minecraft:sign",
        "minecraft:hanging_sign",
        "minecraft:mob_spawner",
        "minecraft:trial_spawner",
    ]
    .contains(&kind.name())
}

/// The data of an item (`TypedEntityData.loadInto`): `entry` as it is with `data` merged in
/// it, then loaded. Its components stay.
pub(crate) fn merge(
    block: Block,
    pos: [i32; 3],
    entry: &Compound,
    data: &Compound,
) -> Result<Compound, Unsupported> {
    let metadata = ["id", "x", "y", "z", "keepPacked", "components"];
    let mut merged = without(entry, &metadata);
    merge_into(&mut merged, &without(data, &["components"]));
    let mut loaded = load(block, pos, Some(entry), &merged)?;
    if let Some(components) = entry.get("components") {
        loaded.insert("components", components.clone());
    }
    Ok(loaded)
}

/// `CompoundTag.merge`: two compounds under a name are merged in turn.
fn merge_into(into: &mut Compound, from: &Compound) {
    for (key, value) in from.iter() {
        let merged = match (into.get(&key.to_string_lossy()), value) {
            (Some(Tag::Compound(old)), Tag::Compound(new)) => {
                let mut old = old.clone();
                merge_into(&mut old, new);
                Tag::Compound(old)
            }
            _ => value.clone(),
        };
        into.insert(key.clone(), merged);
    }
}

/// `applyImplicitComponents` of a stack which says nothing of them: what a block entity takes
/// from its item is at its default, whatever the data said. The loot table stays.
pub(crate) fn reset_implicit(block: Block, entry: &mut Compound) {
    let container = container::kind(block).is_some();
    let holds = campfire::is_campfire(block)
        || block.class() == "ShelfBlock"
        || block == Block::CHISELED_BOOKSHELF;
    if container || holds {
        if entry.get("Items").is_some() {
            entry.insert("Items", Tag::List(Vec::new()));
        }
        if container {
            *entry = without(entry, &["CustomName", "lock"]);
        }
    } else if kind_of(block).is_some_and(|kind| kind.name() == "minecraft:banner") {
        *entry = without(entry, &["CustomName", "patterns"]);
    } else if let Some(kind) = sign::kind(block) {
        // The default of the components of a sign's item wins over the data's texts.
        let blank = sign::entity(kind, [0; 3]);
        let keys = ["front_text", "back_text", "is_waxed"];
        *entry = without(entry, &keys);
        for key in keys {
            if let Some(value) = blank.get(key) {
                entry.insert(key, value.clone());
            }
        }
    } else if block == Block::ENCHANTING_TABLE {
        *entry = without(entry, &["CustomName"]);
    }
}

/// The entry of `block` at `pos` before any data.
pub(crate) fn fresh(block: Block, pos: [i32; 3]) -> Option<Compound> {
    if let Some(kind) = container::kind(block) {
        return Some(container::entity(kind, pos));
    }
    if let Some(kind) = sign::kind(block) {
        return Some(sign::entity(kind, pos));
    }
    let kind = block_entity::kind(block)?;
    let read = campfire::is_campfire(block)
        || block == Block::CHISELED_BOOKSHELF
        || READ.contains(&kind.name());
    read.then(|| block_entity::entity(kind, pos))
}

/// Whether the data of `block` can be read at all.
pub(crate) fn taken(block: Block) -> bool {
    fresh(block, [0; 3]).is_some()
}

/// Whether [`load`] keeps a part of the previous entry, which `data` does not say.
pub(crate) fn keeps_old(block: Block, data: &Compound) -> bool {
    let compound = |key| matches!(data.get(key), Some(Tag::Compound(_)));
    // A beacon keeps its levels, a jukebox the song of the disc which stays.
    matches!(block, Block::BEACON | Block::JUKEBOX)
        || block == Block::SPAWNER && data.get("SpawnData").is_none()
        || block == Block::VAULT && !(compound("shared_data") && compound("server_data"))
}

/// What one command has read of its data, so that a `/fill` reads it once for all its blocks.
pub(crate) type Read = Option<(Block, Compound)>;

#[cfg(test)]
thread_local! {
    /// How many times this thread has read a block entity.
    pub(crate) static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether this server reads all of the `block_entity_data` of an item: the blocks of its type
/// take data, and lose none of this one.
pub(crate) fn reads(value: Option<&Tag>) -> bool {
    let Some(Tag::Compound(data)) = value else {
        return false;
    };
    let id = data.get("id").and_then(Identifier::from_nbt);
    let block = id.and_then(|id| {
        let mut blocks = (0..).map_while(Block::from_id);
        blocks.find(|&block| kind_of(block).is_some_and(|kind| kind.name() == id.as_str()))
    });
    block.is_some_and(|block| load(block, [0; 3], None, data).is_ok())
}

/// The entry of `block` at `pos` once `data` is loaded over `previous`, which keeps what a
/// block entity does not read again when the data lacks it.
pub(crate) fn load(
    block: Block,
    pos: [i32; 3],
    previous: Option<&Compound>,
    data: &Compound,
) -> Result<Compound, Unsupported> {
    #[cfg(test)]
    READS.with(|reads| reads.set(reads.get() + 1));
    let mut entry = fresh(block, pos).ok_or(Unsupported)?;
    if let Some(Tag::Compound(found)) = data.get("components")
        && !found.is_empty()
    {
        entry.insert("components", Tag::Compound(components(found)?));
    }
    let kept = |key| data.get(key).or_else(|| previous?.get(key));
    if block == Block::DECORATED_POT {
        pot_fields(data, &mut entry)?;
    } else if block == Block::CHISELED_BOOKSHELF {
        // Held as a container, but not one which takes a loot table or a name.
        items(block, data, &mut entry)?;
        let last = data.get("last_interacted_slot").and_then(number);
        let last = Tag::Int(last.map_or(-1, |slot| slot as i32));
        entry.insert("last_interacted_slot", last);
    } else if container::kind(block).is_some() {
        container_fields(block, data, &mut entry)?;
    } else if campfire::is_campfire(block) || block.class() == "ShelfBlock" {
        items(block, data, &mut entry)?;
        if campfire::is_campfire(block) {
            Campfire::read(data).write(&mut entry);
        } else {
            let bottom = data.get("align_items_to_bottom").and_then(number);
            let bottom = Tag::Byte(bottom.is_some_and(|v| v != 0.0).into());
            entry.insert("align_items_to_bottom", bottom);
        }
    } else if sign::kind(block).is_some() {
        let sign = Sign::read(data);
        sign.write(&mut entry);
        if sign.op {
            entry.insert("allow_op_features", Tag::Byte(1));
        }
    } else if block == Block::SPAWNER {
        let mut merged = data.clone();
        if let Some(next) = kept("SpawnData") {
            merged.insert("SpawnData", next.clone());
        }
        Spawner::read(&merged).write(&mut entry);
    } else if block == Block::TRIAL_SPAWNER {
        trial_fields(data, &mut entry);
    } else if block == Block::VAULT {
        vault_fields(data, previous, &mut entry)?;
    } else if block == Block::COMPARATOR {
        let signal = data.get("OutputSignal").and_then(number);
        let signal = Tag::Int(signal.map_or(0, |signal| signal as i32));
        entry.insert("OutputSignal", signal);
    } else if block == Block::BEEHIVE || block == Block::BEE_NEST {
        hive_fields(data, &mut entry);
    } else if block == Block::BEACON {
        beacon_fields(data, previous, &mut entry)?;
    } else if block == Block::JUKEBOX {
        item(data, "RecordItem", &mut entry)?;
        let previous = previous.filter(|previous| same_record(previous, &entry));
        keep_song(&mut entry, data, previous);
    } else {
        // A banner or an enchanting table.
        named(data, &mut entry)?;
        if block != Block::ENCHANTING_TABLE
            && let Some(patterns @ Tag::List(layers)) = data.get("patterns")
            && !layers.is_empty()
        {
            let patterns = component("minecraft:banner_patterns", patterns)?;
            entry.insert("patterns", patterns);
        }
    }
    Ok(entry)
}

/// The component `name` as it is written once read.
fn component(name: &str, value: &Tag) -> Result<Tag, Unsupported> {
    let mut one = Compound::new();
    one.insert(name, value.clone());
    let read = components(&one)?;
    read.get(name).cloned().ok_or(Unsupported)
}

/// A `components` map (`DataComponentMap.CODEC`), which takes no removal.
fn components(found: &Compound) -> Result<Compound, Unsupported> {
    let read = data_components(found).filter(|read| read.removed.is_empty());
    read.and_then(|read| read.write_components())
        .ok_or(Unsupported)
}

fn named(data: &Compound, entry: &mut Compound) -> Result<(), Unsupported> {
    if let Some(name) = data.get("CustomName") {
        // As the text of a sign: what is read in full.
        let (Some(name), None) = Text::from_nbt(name) else {
            return Err(Unsupported);
        };
        entry.insert("CustomName", name.to_nbt());
    }
    Ok(())
}

/// `BeehiveBlockEntity.loadAdditional`: the bees kept, as they are, and the flower they know.
fn hive_fields(data: &Compound, entry: &mut Compound) {
    let bees = match data.get("bees") {
        Some(Tag::List(bees)) if bees.iter().all(|bee| matches!(bee, Tag::Compound(_))) => {
            bees.clone()
        }
        _ => Vec::new(),
    };
    entry.insert("bees", Tag::List(bees));
    if let Some(flower @ Tag::IntArray(at)) = data.get("flower_pos")
        && at.len() == 3
    {
        entry.insert("flower_pos", flower.clone());
    }
}

/// Whether the jukebox of `previous` holds the disc of `entry`, both as this server saves it.
pub(crate) fn same_record(previous: &Compound, entry: &Compound) -> bool {
    let mut kept = Compound::new();
    item(previous, "RecordItem", &mut kept).is_ok()
        && kept.get("RecordItem") == entry.get("RecordItem")
}

/// `BeaconBlockEntity.loadAdditional`: its powers, name and lock. The levels are not read: they
/// stay what was last measured, none for a beacon which is new.
fn beacon_fields(
    data: &Compound,
    previous: Option<&Compound>,
    entry: &mut Compound,
) -> Result<(), Unsupported> {
    let kept = |key| crate::game::beacons::kept(data, key);
    let (primary, secondary) = (kept("primary_effect"), kept("secondary_effect"));
    crate::game::beacons::keep(entry, primary, secondary);
    if let Some(lock @ Tag::Compound(_)) = data.get("lock") {
        entry.insert("lock", lock.clone());
    }
    let levels = previous.and_then(|previous| previous.get("Levels"));
    entry.insert("Levels", levels.cloned().unwrap_or(Tag::Int(0)));
    named(data, entry)
}

/// The one item under `key`, left out if it cannot be read (`ItemStack.CODEC`).
fn item(data: &Compound, key: &str, entry: &mut Compound) -> Result<(), Unsupported> {
    if let Some(Tag::Compound(found)) = data.get(key)
        && let Some(stack) = data_stack(found).map_err(|()| Unsupported)?
    {
        entry.insert(key, Tag::Compound(stack.entry()));
    }
    Ok(())
}

/// `DecoratedPotBlockEntity.loadAdditional`: its sherds, and a loot table or else its stack.
fn pot_fields(data: &Compound, entry: &mut Compound) -> Result<(), Unsupported> {
    if let Some(sherds @ Tag::Compound(_)) = data.get("sherds") {
        entry.insert("sherds", sherds.clone());
    }
    if !loot_table(data, entry) {
        return item(data, "item", entry);
    }
    Ok(())
}

/// `tryLoadLootTable`: the table of `data` and its seed, a `long`. False without a table.
fn loot_table(data: &Compound, entry: &mut Compound) -> bool {
    let table = data.get("LootTable").filter(|t| identifier(t).is_some());
    let Some(table) = table else {
        return false;
    };
    entry.insert("LootTable", table.clone());
    let seed = data.get("LootTableSeed").and_then(|seed| match seed {
        Tag::Long(seed) => Some(*seed),
        other => number(other).map(|seed| seed as i64),
    });
    if let Some(seed) = seed.filter(|&seed| seed != 0) {
        entry.insert("LootTableSeed", Tag::Long(seed));
    }
    true
}

/// `ContainerHelper.loadAllItems`: an entry which cannot be read, or whose slot is not in the
/// container, is left out.
fn items(block: Block, data: &Compound, entry: &mut Compound) -> Result<(), Unsupported> {
    let mut slots = vec![Slot::Empty; container::size(block)];
    if let Some(Tag::List(list)) = data.get("Items") {
        for found in list {
            let Tag::Compound(found) = found else {
                continue;
            };
            // `UNSIGNED_BYTE`, 0 if it is missing.
            let index = found.get("Slot").map_or(Some(0.0), number);
            let index = index.map(|index| usize::from(index as i64 as u8));
            if let Some(stack) = data_stack(found).map_err(|()| Unsupported)?
                && let Some(slot) = index.and_then(|index| slots.get_mut(index))
            {
                *slot = Slot::Stack(stack);
            }
        }
    }
    container::write(entry, &slots);
    Ok(())
}

/// `entry` but for `keys`.
pub(crate) fn without(entry: &Compound, keys: &[&str]) -> Compound {
    let mut kept = Compound::new();
    for (key, value) in entry.iter() {
        if !keys.contains(&&*key.to_string_lossy()) {
            kept.insert(key.clone(), value.clone());
        }
    }
    kept
}

fn container_fields(
    block: Block,
    data: &Compound,
    entry: &mut Compound,
) -> Result<(), Unsupported> {
    named(data, entry)?;
    if let Some(lock @ Tag::Compound(_)) = data.get("lock") {
        entry.insert("lock", lock.clone());
    }
    let takes_loot = FurnaceKind::of(block).is_none() && block != Block::BREWING_STAND;
    if takes_loot && loot_table(data, entry) {
        *entry = without(entry, &["Items"]);
    } else {
        items(block, data, entry)?;
    }
    if FurnaceKind::of(block).is_some() {
        Furnace::read(data).write(entry);
    } else if block == Block::BREWING_STAND {
        let slots = container::read(block, entry).unwrap_or_default();
        Brewing::read(data, &slots).write(entry);
    } else if block == Block::HOPPER {
        let wait = data.get("TransferCooldown").and_then(number);
        let wait = Tag::Int(wait.map_or(-1, |ticks| ticks as i32));
        entry.insert("TransferCooldown", wait);
    } else if block == Block::CRAFTER {
        let int = |key| Tag::Int(data.get(key).and_then(number).map_or(0, |v| v as i32));
        entry.insert("crafting_ticks_remaining", int("crafting_ticks_remaining"));
        entry.insert("triggered", int("triggered"));
        let slots = container::read(block, entry).unwrap_or_default();
        container::write_disabled(entry, container::disabled(data, &slots));
    }
    Ok(())
}

fn trial_fields(data: &Compound, entry: &mut Compound) {
    for key in ["normal_config", "ominous_config"] {
        if let Some(config @ (Tag::String(_) | Tag::Compound(_))) = data.get(key) {
            entry.insert(key, config.clone());
        }
    }
    for (key, least, most) in [
        ("required_player_range", 1.0, 128.0),
        ("target_cooldown_length", 0.0, f64::from(i32::MAX)),
    ] {
        let value = data.get(key).and_then(number);
        if let Some(value) = value.filter(|value| (least..=most).contains(value)) {
            entry.insert(key, Tag::Int(value as i32));
        }
    }
    trial_spawner::Data::read(data).write(entry);
}

fn vault_fields(
    data: &Compound,
    previous: Option<&Compound>,
    entry: &mut Compound,
) -> Result<(), Unsupported> {
    let compound = |of: &Compound, key: &str| match of.get(key) {
        Some(Tag::Compound(found)) => Some(found.clone()),
        _ => None,
    };
    let mut merged = Compound::new();
    for key in ["shared_data", "server_data"] {
        let kept = compound(data, key).or_else(|| compound(previous?, key));
        if let Some(kept) = kept {
            merged.insert(key, Tag::Compound(kept));
        }
    }
    let config = compound(data, "config");
    // The items which a vault shows, asks for and has yet to let out.
    let under = |of: &Option<Compound>, key: &str| of.as_ref()?.get(key).cloned();
    let shared = compound(&merged, "shared_data");
    let server = compound(&merged, "server_data");
    let mut items = vec![under(&config, "key_item"), under(&shared, "display_item")];
    if let Some(Tag::List(list)) = under(&server, "items_to_eject") {
        items.extend(list.into_iter().map(Some));
    }
    for found in items.into_iter().flatten() {
        if let Tag::Compound(found) = found {
            data_stack(&found).map_err(|()| Unsupported)?;
        }
    }
    if let Some(config) = config {
        entry.insert("config", Tag::Compound(config));
    }
    vault::Data::read(&merged).write(entry);
    Ok(())
}
