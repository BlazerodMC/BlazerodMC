//! The block entities of the containers, barrels, chests and furnaces
//! (`BaseContainerBlockEntity`, `RandomizableContainerBlockEntity`): what their entry of the
//! chunk file says.

use blazerod_data::{Block, BlockEntityType, Item};
use blazerod_nbt::{Compound, Tag};

use crate::block_data::without;
use crate::block_entity;
use crate::brewing::Brewing;
use crate::campfire;
use crate::furnace::{Furnace, FurnaceKind};
use crate::inventory::{Slot, Stack, read_slot};
use crate::player::{codec_int, identifier, number};

/// `getContainerSize` of a barrel and of one chest.
pub const SLOTS: usize = 27;
/// `ItemContainerContents.MAX_SIZE`.
const MAX_CONTENTS: usize = 256;
const POT: &str = "minecraft:decorated_pot";

/// The block entity of a container, `None` for any other block.
#[must_use]
pub fn kind(block: Block) -> Option<BlockEntityType> {
    let name = match block.class() {
        "BarrelBlock" => "minecraft:barrel",
        "TrappedChestBlock" => "minecraft:trapped_chest",
        "ChestBlock" | "CopperChestBlock" | "WeatheringCopperChestBlock" => "minecraft:chest",
        "FurnaceBlock" => "minecraft:furnace",
        "BlastFurnaceBlock" => "minecraft:blast_furnace",
        "SmokerBlock" => "minecraft:smoker",
        "BrewingStandBlock" => "minecraft:brewing_stand",
        "HopperBlock" => "minecraft:hopper",
        "DropperBlock" => "minecraft:dropper",
        "DispenserBlock" => "minecraft:dispenser",
        "CrafterBlock" => "minecraft:crafter",
        "ShulkerBoxBlock" => "minecraft:shulker_box",
        // It has no menu.
        "ChiseledBookShelfBlock" => "minecraft:chiseled_bookshelf",
        "DecoratedPotBlock" => "minecraft:decorated_pot",
        _ => return None,
    };
    BlockEntityType::from_name(name)
}

/// The block entity of a block whose items are held: a container, or a campfire or a shelf,
/// which no menu or hopper looks into.
pub(crate) fn held_kind(block: Block) -> Option<BlockEntityType> {
    let campfire = || campfire::is_campfire(block).then(|| block_entity::kind(block));
    let shelf = || (block.class() == "ShelfBlock").then(|| block_entity::kind(block));
    kind(block)
        .or_else(|| campfire().flatten())
        .or_else(|| shelf().flatten())
}

/// A new entry, of an empty container at `pos`.
pub(crate) fn entity(kind: BlockEntityType, [x, y, z]: [i32; 3]) -> Compound {
    let mut entity = Compound::new();
    entity.insert("id", Tag::String(kind.name().into()));
    for (key, value) in [("x", x), ("y", y), ("z", z)] {
        entity.insert(key, Tag::Int(value));
    }
    entity.insert("keepPacked", Tag::Byte(0));
    // A decorated pot keeps its one stack as `item`.
    if kind.name() != POT {
        entity.insert("Items", Tag::List(Vec::new()));
    }
    if kind.name() == "minecraft:chiseled_bookshelf" {
        entity.insert("last_interacted_slot", Tag::Int(-1));
    }
    if kind.name() == "minecraft:hopper" {
        entity.insert("TransferCooldown", Tag::Int(-1));
    }
    let furnaces = ["furnace", "blast_furnace", "smoker"];
    if furnaces.contains(&kind.name().trim_start_matches("minecraft:")) {
        Furnace::default().write(&mut entity);
    }
    if kind.name() == "minecraft:brewing_stand" {
        Brewing::new().write(&mut entity);
    }
    entity
}

/// Whether the item is a shulker box, which goes into no other (`canFitInsideContainerItems`).
pub(crate) fn is_shulker_box(item: Item) -> bool {
    item.name().ends_with("shulker_box")
}

/// `getContainerSize`, of the blocks which keep `Items`.
pub(crate) fn size(block: Block) -> usize {
    let name = block.name().trim_start_matches("minecraft:");
    match name {
        "ender_chest" => 0,
        "barrel" => SLOTS,
        "furnace" | "blast_furnace" | "smoker" => 3,
        "hopper" | "brewing_stand" => 5,
        "decorated_pot" => 1,
        "dispenser" | "dropper" | "crafter" => 9,
        "chiseled_bookshelf" => 6,
        _ if name.ends_with("chest") || name.ends_with("shulker_box") => SLOTS,
        _ if name.ends_with("campfire") => 4,
        _ if name.ends_with("_shelf") => 3,
        _ => 0,
    }
}

/// The entry of each slot of `Items` which vanilla keeps (`ContainerHelper.loadAllItems`): inside
/// the container, the last one. One which cannot be read does not take the place of one which can.
pub(crate) fn listed(block: Block, entity: &Compound) -> Vec<(usize, Slot, &Tag)> {
    if block == Block::DECORATED_POT {
        let item = entity.get("item").map(|entry| (0, read_slot(entry), entry));
        return item.into_iter().collect();
    }
    let mut slots: Vec<Option<(Slot, &Tag)>> = vec![None; size(block)];
    if let Some(Tag::List(items)) = entity.get("Items") {
        for entry in items {
            let Tag::Compound(data) = entry else {
                continue;
            };
            // `UNSIGNED_BYTE`, 0 if it is missing.
            let index = match data.get("Slot") {
                None => Some(0),
                Some(tag) => number(tag).map(|slot| usize::from(slot as i64 as u8)),
            };
            let Some(kept) = index.and_then(|index| slots.get_mut(index)) else {
                continue;
            };
            let read = read_slot(entry);
            let readable = matches!(read, Slot::Stack(_));
            if readable || !matches!(kept, Some((Slot::Stack(_), _))) {
                *kept = Some((read, entry));
            }
        }
    }
    let kept = slots.into_iter().enumerate();
    kept.filter_map(|(index, kept)| kept.map(|(read, entry)| (index, read, entry)))
        .collect()
}

/// Whether the block entity keeps counters and ticks: a furnace, a brewing stand or a campfire.
/// None is a `RandomizableContainerBlockEntity`.
pub(crate) fn ticks(block: Block) -> bool {
    FurnaceKind::of(block).is_some()
        || block == Block::BREWING_STAND
        || campfire::is_campfire(block)
}

/// Whether the block entity fills itself from a loot table (`RandomizableContainer`).
fn takes_loot(block: Block) -> bool {
    !ticks(block) && !matches!(block.class(), "ShelfBlock" | "ChiseledBookShelfBlock")
}

fn keeps_name(block: Block) -> bool {
    campfire::is_campfire(block) || block.class() == "ShelfBlock"
}

/// Whether the block entity does something each tick.
pub(crate) fn has_tick(block: Block) -> bool {
    ticks(block) || block == Block::HOPPER || block == Block::CRAFTER
}

/// Whether the items of the container are still to be rolled. A block which ticks ignores
/// `LootTable`.
pub(crate) fn awaits_loot(block: Block, entity: &Compound) -> bool {
    takes_loot(block) && entity.get("LootTable").is_some()
}

/// The slots of a container. `None` if it has a loot table: its items are not there yet.
pub(crate) fn read(block: Block, entity: &Compound) -> Option<Box<[Slot]>> {
    if awaits_loot(block, entity) {
        return None;
    }
    let mut slots = vec![Slot::Empty; size(block)];
    for (index, read, _) in listed(block, entity) {
        slots[index] = read;
    }
    Some(slots.into())
}

/// Replaces `Items` with these slots (`ContainerHelper.saveAllItems`). The rest of the entry is
/// left as it is.
pub(crate) fn write(entity: &mut Compound, slots: &[Slot]) {
    if entity.get("id") == Some(&Tag::String(POT.into())) {
        match slots.first() {
            Some(Slot::Stack(stack)) => {
                entity.insert("item", Tag::Compound(Stack::entry(stack)));
            }
            Some(Slot::Unreadable(tag)) => {
                entity.insert("item", Tag::clone(tag));
            }
            _ => *entity = without(entity, &["item"]),
        }
        return;
    }
    let items = slots.iter().zip(0_i8..).filter_map(|(slot, index)| {
        let mut entry = match slot {
            Slot::Empty => return None,
            Slot::Stack(stack) => Stack::entry(stack),
            // As it came, with its `Slot`.
            Slot::Unreadable(tag) => return Some(Tag::clone(tag)),
        };
        entry.insert("Slot", Tag::Byte(index));
        Some(Tag::Compound(entry))
    });
    entity.insert("Items", Tag::List(items.collect()));
}

/// The empty ones of `slots`, one bit each, of the sixteen first.
pub(crate) fn empty_slots(slots: &[Slot]) -> u16 {
    let empty = slots.iter().take(16).enumerate();
    let empty = empty.map(|(at, slot)| u16::from(*slot == Slot::Empty) << at);
    empty.sum()
}

/// `disabled_slots` of a crafter which holds `slots`: what names no empty slot is left out.
pub(crate) fn disabled(entity: &Compound, slots: &[Slot]) -> u16 {
    let Some(Tag::IntArray(listed)) = entity.get("disabled_slots") else {
        return 0;
    };
    let bits = listed.iter().filter(|&&slot| (0..16).contains(&slot));
    bits.fold(0, |all, &slot| all | 1 << slot) & empty_slots(slots)
}

pub(crate) fn write_disabled(entity: &mut Compound, disabled: u16) {
    let listed = (0..16).filter(|slot| disabled & 1 << slot != 0);
    entity.insert("disabled_slots", Tag::IntArray(listed.collect()));
}

/// The fields which the `components` of a placed stack give to the entry of its container
/// (`applyComponentsFromItemStack`), or `None` if some of it would be lost: the stack is then not
/// to be placed. `block_entity_data` is not among them: it is loaded before.
pub(crate) fn from_components(block: Block, components: &Compound) -> Option<Compound> {
    let mut fields = Compound::new();
    let mut others = Compound::new();
    for (key, value) in components.iter() {
        let name = key.to_string_lossy();
        // A removed component leaves the field at its default.
        if name.starts_with('!') {
            continue;
        }
        let name = blazerod_protocol::Identifier::parse(&name).ok()?;
        match name.as_str() {
            // A campfire and a shelf keep their name and lock as any other component.
            "minecraft:custom_name" if !keeps_name(block) => {
                fields.insert("CustomName", value.clone());
            }
            "minecraft:lock" if !keeps_name(block) => {
                fields.insert("lock", value.clone());
            }
            "minecraft:container" if block == Block::DECORATED_POT => {
                if let Some(item) = first(contents(value)?) {
                    fields.insert("item", item);
                }
            }
            "minecraft:container" => {
                fields.insert("Items", contents(value)?);
            }
            "minecraft:pot_decorations" if block == Block::DECORATED_POT => {
                fields.insert("sherds", value.clone());
            }
            // A furnace, a brewing stand and a shelf keep it as any other component.
            "minecraft:container_loot" if takes_loot(block) && block != Block::DECORATED_POT => {
                let Tag::Compound(loot) = value else {
                    return None;
                };
                let table = loot.get("loot_table").filter(|t| identifier(t).is_some())?;
                fields.insert("LootTable", table.clone());
                match loot.get("seed").map(number) {
                    Some(Some(seed)) if seed != 0.0 => {
                        fields.insert("LootTableSeed", loot.get("seed")?.clone());
                    }
                    Some(None) => return None,
                    _ => {}
                }
            }
            // Loaded on its own (`block_data`), or in the state of the block.
            "minecraft:block_entity_data" | "minecraft:block_state" => {}
            _ => {
                others.insert(key.clone(), value.clone());
            }
        }
    }
    if !others.is_empty() {
        fields.insert("components", Tag::Compound(others));
    }
    Some(fields)
}

/// The `Items` of a `container` component (`ItemContainerContents`): what is past the container is
/// lost in vanilla too.
fn contents(component: &Tag) -> Option<Tag> {
    let Tag::List(entries) = component else {
        return None;
    };
    if entries.len() > MAX_CONTENTS {
        return None;
    }
    let mut slots: [Option<Compound>; SLOTS] = std::array::from_fn(|_| None);
    for entry in entries {
        let Tag::Compound(entry) = entry else {
            return None;
        };
        let index = entry.get("slot").and_then(codec_int);
        let index = usize::try_from(index?).ok().filter(|&i| i < MAX_CONTENTS)?;
        let Some(Tag::Compound(item)) = entry.get("item") else {
            return None;
        };
        if let Some(slot) = slots.get_mut(index) {
            let mut item = item.clone();
            item.insert("Slot", Tag::Byte(index as i8));
            *slot = Some(item);
        }
    }
    let items = slots.into_iter().flatten().map(Tag::Compound);
    Some(Tag::List(items.collect()))
}

/// The stack of the first slot of `Items`, without its `Slot` (`copyOne`).
fn first(items: Tag) -> Option<Tag> {
    let Tag::List(items) = items else {
        return None;
    };
    let zero = |entry: &&Compound| entry.get("Slot") == Some(&Tag::Byte(0));
    let entries = items.iter().filter_map(|entry| match entry {
        Tag::Compound(entry) => Some(entry),
        _ => None,
    });
    let first = entries.into_iter().find(zero)?;
    Some(Tag::Compound(without(first, &["Slot"])))
}

#[cfg(test)]
mod tests;
