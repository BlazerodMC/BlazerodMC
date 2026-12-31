//! What the block entity of a broken block holds, read from the NBT which the chunk keeps:
//! `preRemoveSideEffects` and the copy functions of the loot tables.

use blazerod_data::synced::TAGS;
use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_worldgen::random::RandomSource;

use crate::container::listed;
use crate::furnace::{Furnace, FurnaceKind};
use crate::game::Game;
use crate::inventory::{Slot, Stack, read_slot};
use crate::loot::COPIED;

/// `EntityType.ITEM`'s width.
const WIDTH: f64 = 0.25;
/// `setDefaultPickUpDelay`.
const DEFAULT_DELAY: i32 = 10;
/// The spread of the speed in `Containers.dropItemStack`.
const SPREAD: f64 = 0.114_850_001_711_398_36;

fn is_shulker(block: Block) -> bool {
    block.name().ends_with("shulker_box")
}

fn is_hive(block: Block) -> bool {
    block.class() == "BeehiveBlock"
}

/// The items which the block lets out when it goes. A shulker box keeps its own.
fn contents(block: Block, entity: &Compound) -> Vec<Slot> {
    if is_shulker(block) {
        return Vec::new();
    }
    let single = match block.name() {
        "minecraft:decorated_pot" => Some("item"),
        "minecraft:jukebox" => Some("RecordItem"),
        "minecraft:lectern" => Some("Book"),
        _ => None,
    };
    let single = single.and_then(|key| entity.get(key)).map(read_slot);
    let listed = listed(block, entity).into_iter().map(|(_, read, _)| read);
    listed.chain(single).collect()
}

/// The `sherds` of a decorated pot, in the order vanilla drops them.
fn sherds(entity: &Compound) -> impl Iterator<Item = Slot> {
    let sherds = compound(entity.get("sherds"));
    let sides = SIDES.into_iter();
    sides.filter_map(move |side| sherds.and_then(|sherds| sherds.get(side)).map(read_slot))
}

fn cracked(state: BlockState) -> bool {
    state.properties().any(|p| p == ("cracked", "true"))
}

/// `DecoratedPotBlock.playerWillDestroy`: a tool cracks the pot, which then lets its sherds go,
/// unless it has silk touch (`#prevents_decorated_pot_shattering`).
pub(in crate::game) fn shattered(state: BlockState, held: Item, silk_touch: bool) -> BlockState {
    let tags = TAGS.iter().find(|t| t.registry == "minecraft:item");
    let tag = "minecraft:breaks_decorated_pots";
    let breaking = tags.and_then(|t| t.tags.iter().find(|t| t.0 == tag));
    let breaks = breaking.is_some_and(|t| t.1.contains(&held.id()));
    if state.block().name() != "minecraft:decorated_pot" || !breaks || silk_touch {
        return state;
    }
    let others = |other: BlockState| {
        let mut properties = state.properties();
        properties.all(|p| p.0 == "cracked" || other.properties().any(|q| p == q))
    };
    let mut states = state.block().states();
    states
        .find(|&other| cracked(other) && others(other))
        .unwrap_or(state)
}

/// Why breaking `state` would lose a part of what `entity` holds, if it would. `releases`: the
/// bees of a hive come out of it, broken without silk touch outside creative mode.
pub(in crate::game) fn kept_back(
    state: BlockState,
    entity: &Compound,
    releases: bool,
) -> Option<&'static str> {
    let block = state.block();
    if releases && is_hive(block) && filled(entity.get("bees")).is_some() {
        return Some("bees, and there is no mob to let out");
    }
    // A shulker box keeps its table in its item; vanilla rolls any other one here.
    let rolls = !is_shulker(block) && !block.name().contains("suspicious_");
    if rolls && crate::container::awaits_loot(block, entity) {
        return Some("a loot table which is not rolled yet");
    }
    let unreadable = |read: Slot| matches!(read, Slot::Unreadable(_));
    let pot = block.name() == "minecraft:decorated_pot" && cracked(state);
    (contents(block, entity).into_iter().any(unreadable) || pot && sherds(entity).any(unreadable))
        .then_some("an item which cannot be read")
}

fn compound(tag: Option<&Tag>) -> Option<&Compound> {
    match tag {
        Some(Tag::Compound(compound)) => Some(compound),
        _ => None,
    }
}

/// A list or a compound with something in it.
fn filled(tag: Option<&Tag>) -> Option<Tag> {
    let filled = match tag? {
        Tag::List(list) => !list.is_empty(),
        Tag::Compound(compound) => !compound.is_empty(),
        _ => true,
    };
    tag.filter(|_| filled).cloned()
}

/// The `container` component of a shulker box (`ItemContainerContents`).
fn container(block: Block, entity: &Compound) -> Option<Tag> {
    let slots = listed(block, entity)
        .into_iter()
        .filter_map(|(index, read, entry)| {
            let data = compound(Some(entry))?;
            // The count as read: 1 for one which is out of range.
            let count = match &read {
                Slot::Stack(stack) => Some(Tag::Int(stack.count)),
                _ => data.get("count").cloned(),
            };
            let mut item = Compound::new();
            for (key, value) in data.iter() {
                if !matches!(key.as_bytes(), b"Slot" | b"count") {
                    item.insert(key.clone(), value.clone());
                }
            }
            // A file says it, a component leaves it out.
            if let Some(count) = count.filter(|count| *count != Tag::Int(1)) {
                item.insert("count", count);
            }
            let mut slot = Compound::new();
            slot.insert("slot", Tag::Int(index as i32));
            slot.insert("item", Tag::Compound(item));
            Some(Tag::Compound(slot))
        });
    filled(Some(&Tag::List(slots.collect())))
}

/// The four faces of a decorated pot, in the order vanilla drops them.
const SIDES: [&str; 4] = ["left", "back", "front", "right"];

/// `PotDecorations`: nothing for the four bricks of the item, empty for a pot without any.
fn decorations(entity: &Compound) -> Option<Tag> {
    let sherds = compound(entity.get("sherds"));
    let brick = |side| {
        let side = compound(sherds.and_then(|sherds| sherds.get(side)));
        side.and_then(|side| side.get("id")) == Some(&Tag::String("minecraft:brick".into()))
    };
    let bricks = SIDES.into_iter().all(brick);
    (!bricks).then(|| Tag::Compound(sherds.cloned().unwrap_or_default()))
}

/// `BlockItemStateProperties`, of the two properties the tables copy, when not the default.
fn block_state(state: BlockState) -> Option<Tag> {
    let mut properties = Compound::new();
    let default = state.block().default_state();
    for (key, value) in state.properties() {
        let copied = ["honey_level", "copper_golem_pose"].contains(&key);
        if copied && !default.properties().any(|d| d == (key, value)) {
            properties.insert(key, Tag::String(value.into()));
        }
    }
    filled(Some(&Tag::Compound(properties)))
}

/// The components which the loot table copies to the item: `copied` has one bit per name of
/// [`COPIED`]. What has the value of the item is left out, so that the stacks still merge.
pub(super) fn components(entity: &Compound, copied: u32, state: BlockState) -> Compound {
    let mut components = Compound::new();
    let block = state.block();
    let extra = compound(entity.get("components"));
    for (bit, name) in COPIED.into_iter().enumerate() {
        if copied & (1 << bit) == 0 {
            continue;
        }
        let extra = || extra.and_then(|extra| extra.get(name)).cloned();
        // What the block entity has a field for is only read from the field.
        let value = match name {
            // A golem statue has none, and a skull names its own differently.
            "minecraft:custom_name" if block.name().ends_with("copper_golem_statue") => extra(),
            "minecraft:custom_name" => {
                let skull = block.name().ends_with("_head") || block.name().ends_with("_skull");
                let key = if skull { "custom_name" } else { "CustomName" };
                entity.get(key).cloned()
            }
            "minecraft:lock" => filled(entity.get("lock")),
            "minecraft:container" => container(block, entity),
            "minecraft:container_loot" => entity.get("LootTable").map(|table| {
                let mut loot = Compound::new();
                loot.insert("loot_table", table.clone());
                if let Some(seed) = entity.get("LootTableSeed") {
                    loot.insert("seed", seed.clone());
                }
                Tag::Compound(loot)
            }),
            "minecraft:banner_patterns" => filled(entity.get("patterns")),
            "minecraft:bees" => filled(entity.get("bees")),
            "minecraft:profile" => entity.get("profile").cloned(),
            "minecraft:note_block_sound" => entity.get("note_block_sound").cloned(),
            "minecraft:pot_decorations" => decorations(entity),
            "minecraft:block_state" => block_state(state),
            // Only among the components the block entity does not make fields of.
            _ => extra(),
        };
        if let Some(value) = value {
            components.insert(name, value);
        }
    }
    components
}

/// `collectComponents`, which creative mode gives whole: the fields named in `fields`, and every
/// component kept beside them.
fn whole(entity: &Compound, state: BlockState, fields: &[&str]) -> Compound {
    let mask = COPIED.iter().enumerate().filter(|(_, name)| {
        let name = name.strip_prefix("minecraft:");
        name.is_some_and(|name| fields.contains(&name))
    });
    let mask = mask.fold(0, |all, (bit, _)| all | 1 << bit);
    let mut whole = components(entity, mask, state);
    if let Some(extra) = compound(entity.get("components")) {
        for (key, value) in extra.iter() {
            if whole.get(&key.to_string_lossy()).is_none() {
                whole.insert(key.clone(), value.clone());
            }
        }
    }
    whole
}

impl Game {
    /// Lets out what the blocks which went held, whatever took their place and whatever the
    /// game rules (`BlockEntity.preRemoveSideEffects`).
    pub(in crate::game) fn spill_removed(&mut self) {
        for ([x, y, z], state, entity) in std::mem::take(&mut self.chunks.removed_entities) {
            self.spill(BlockPos { x, y, z }, state, &entity);
        }
    }

    fn spill(&mut self, pos: BlockPos, state: BlockState, entity: &Compound) {
        let block = state.block();
        let corner = [pos.x, pos.y, pos.z].map(f64::from);
        if is_shulker(block) {
            return;
        }
        // A block which went otherwise than broken by a player still draws its loot.
        let unpacked = self.unpacked(pos, block, entity, None);
        let entity = unpacked.as_ref().unwrap_or(entity);
        for read in contents(block, entity) {
            let Slot::Stack(stack) = read else {
                continue;
            };
            let [x, y, z] = corner;
            match block.name() {
                // `LecternBlockEntity`: on the side the reader stands.
                "minecraft:lectern" => {
                    let mut properties = state.properties();
                    let facing = properties.find(|p| p.0 == "facing").map(|p| p.1);
                    let (dx, dz) = match facing {
                        Some("north") => (0.0, -0.25),
                        Some("south") => (0.0, 0.25),
                        Some("west") => (-0.25, 0.0),
                        _ => (0.25, 0.0),
                    };
                    self.spawn_held([x + 0.5 + dx, y + 1.0, z + 0.5 + dz], stack);
                }
                // `JukeboxBlockEntity.popOutTheItem`.
                "minecraft:jukebox" => self.pop_disc(corner, stack),
                _ => self.scatter(corner, &stack),
            }
        }
        // `AbstractFurnaceBlockEntity.preRemoveSideEffects`: what the furnace still owes.
        if FurnaceKind::of(block).is_some() {
            let random = &mut self.entities.random;
            let points = Furnace::read(entity).take_experience(|| random.next_float());
            self.award_experience(corner.map(|at| at + 0.5), [0.0; 3], points);
        }
    }

    /// `playerWillDestroy` of the two blocks which do not let creative mode lose what they hold.
    pub(in crate::game) fn spill_creative(
        &mut self,
        pos: BlockPos,
        state: BlockState,
        entity: &Compound,
    ) {
        let corner = [pos.x, pos.y, pos.z].map(f64::from);
        let block = state.block();
        let (fields, position): (&[&str], _) = if is_shulker(block) {
            // With a table not rolled, vanilla rolls it and finds the box filled.
            let holds = container(block, entity).is_some() || entity.get("LootTable").is_some();
            if !holds {
                return;
            }
            let fields = &["custom_name", "container", "lock", "container_loot"];
            (fields, corner.map(|at| at + 0.5))
        } else if is_hive(block) {
            let honey = block_state(state).is_some();
            let holds = filled(entity.get("bees")).is_some() || honey;
            if !holds || !self.loot.block_drops {
                return;
            }
            (&["bees", "block_state"], corner)
        } else {
            return;
        };
        let Some(item) = Item::from_name(block.name()) else {
            return;
        };
        let components = Tag::Compound(whole(entity, state, fields));
        let stack = crate::crafting::stack(item, 1, Some(&components));
        self.spawn_held(position, stack);
    }

    /// `JukeboxBlockEntity.popOutTheItem`: where the disc comes out of the block at `corner`.
    pub(in crate::game) fn pop_disc(&mut self, [x, y, z]: [f64; 3], stack: Stack) {
        let random = &mut self.entities.random;
        let mut off = || f64::from((random.next_float() - 0.5) * 0.7);
        let position = [x + 0.5 + off(), y + f64::from(1.01_f32), z + 0.5 + off()];
        self.spawn_held(position, stack);
    }

    fn spawn_held(&mut self, position: [f64; 3], stack: Stack) {
        let mut item = self.new_item(position, stack);
        item.pickup_delay = DEFAULT_DELAY;
        self.add_item(item);
    }

    /// `Containers.dropItemStack`: somewhere in the block, a few at a time.
    pub(in crate::game) fn scatter(&mut self, corner: [f64; 3], stack: &Stack) {
        let random = &mut self.entities.random;
        let [x, y, z] = corner;
        let position = [
            x + random.next_double() * (1.0 - WIDTH) + WIDTH / 2.0,
            y + random.next_double() * (1.0 - WIDTH),
            z + random.next_double() * (1.0 - WIDTH) + WIDTH / 2.0,
        ];
        let mut left = stack.count;
        while left > 0 {
            let random = &mut self.entities.random;
            let count = left.min(random.next_int_bounded(21) + 10);
            let velocity = [0.0, 0.2, 0.0]
                .map(|mode| mode + SPREAD * (random.next_double() - random.next_double()));
            let mut item = self.new_item(position, stack.with_count(count));
            item.velocity = velocity;
            self.add_item(item);
            left -= count;
        }
    }

    /// The `sherds` which a cracked decorated pot drops instead of itself.
    pub(super) fn pop_sherds(&mut self, pos: BlockPos, entity: &Compound) {
        for read in sherds(entity) {
            if let Slot::Stack(stack) = read {
                self.pop_resource(pos, stack);
            }
        }
    }
}

#[cfg(test)]
mod tests;
