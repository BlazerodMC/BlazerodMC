//! The items which change the block they are used on (`BlockTransformer`): axes, hoes, shovels
//! and whatever carries the component, by the rules of the vanilla datapack. Honeycomb waxes by
//! the same rules, by hand (`HoneycombItem.useOn`) and out of a dispenser. Here too, water poured
//! on dirt (`PotionItem.useOn`).

use std::collections::HashMap;
use std::sync::LazyLock;

use blazerod_data::{BLOCK_TRANSFORMERS, Block, BlockState, ParticleType, SoundEvent, properties};
use blazerod_nbt::Tag;
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_worldgen::feature::{BlockProvider, Heightmap, Level};
use blazerod_worldgen::random::RandomSource;
use serde_json::Value;

use super::Game;
use super::cauldrons::is_water;
use super::combat::shield::Shield;
use super::drops::TABLES;
use super::eating::remainder;
use super::place::{BLOCKS_SOURCE, Click};
use crate::block::{Direction, connected, has_tag};
use crate::collision::BlockView;
use crate::crafting;
use crate::entity_data::SHIFT;
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::loaded_chunks::LoadedChunks;
use crate::loot::{Context, Tool};
use crate::world_change::UPDATE_ALL;

const HONEYCOMB: &str = "minecraft:honeycomb";

/// The level events of `TransformParticle`.
fn particle(name: &str) -> Option<i32> {
    match name {
        "scrape" => Some(3005),
        "wax_on" => Some(3003),
        "wax_off" => Some(3004),
        _ => None,
    }
}

/// One entry of a transformer (`BlockTransformData`).
#[derive(Debug)]
struct Transform {
    provider: BlockProvider,
    sound: Option<i32>,
    particle: Option<i32>,
    disallowed: Vec<String>,
    loot: Option<String>,
    from_face: bool,
    shaped: bool,
    copper_chest: bool,
    consume: bool,
    damage: i32,
}

impl Transform {
    fn read(json: &Value) -> Option<Self> {
        let text = |key: &str| json[key].as_str();
        let flag = |key: &str| json[key].as_bool().unwrap_or(true);
        let faces = json["disallowed_faces"].as_array();
        let faces = faces.into_iter().flatten();
        let damage = json["item_damage_per_use"].as_i64().unwrap_or(0);
        Some(Self {
            provider: BlockProvider::read(&json["block_state_provider"]).ok()?,
            sound: match text("sound") {
                Some(name) => Some(super::eating::sound_id(name)?),
                None => None,
            },
            particle: text("particle").and_then(particle),
            disallowed: faces.filter_map(Value::as_str).map(str::to_owned).collect(),
            loot: text("loot").map(str::to_owned),
            from_face: text("drop_strategy") == Some("clicked_face"),
            shaped: flag("update_from_neighbors"),
            copper_chest: text("transform_type") == Some("copper_chest"),
            consume: flag("consume_on_use"),
            damage: i32::try_from(damage).ok()?,
        })
    }
}

/// The transformers of the vanilla datapack, by name.
static TRANSFORMERS: LazyLock<HashMap<&str, Vec<Transform>>> = LazyLock::new(|| {
    let read = |&(name, json): &(&'static str, &str)| {
        let entries: Vec<Value> = serde_json::from_str(json).ok()?;
        let entries = entries.iter().map(Transform::read);
        Some((name, entries.collect::<Option<Vec<_>>>()?))
    };
    let all = BLOCK_TRANSFORMERS.iter().filter_map(|entry| {
        let found = read(entry);
        if found.is_none() {
            log::error!(
                "the block transformer {} does nothing: it is not read",
                entry.0
            );
        }
        found
    });
    all.collect()
});

/// Reads them before the first click.
pub(super) fn load() {
    LazyLock::force(&TRANSFORMERS);
}

/// What the rules see of the world, with its lowest and highest block. They ask for blocks
/// alone.
struct Seen<'a>(&'a LoadedChunks, [i32; 2]);

impl Level for Seen<'_> {
    fn block(&self, [x, y, z]: [i32; 3]) -> BlockState {
        let state = self.0.block_state(x, y, z);
        state.unwrap_or_else(|| Block::VOID_AIR.default_state())
    }

    fn height(&self, _: Heightmap, _: i32, _: i32) -> i32 {
        self.min_y()
    }

    fn biome(&self, _: [i32; 3]) -> u16 {
        0
    }

    fn min_y(&self) -> i32 {
        self.1[0]
    }

    fn max_y(&self) -> i32 {
        self.1[1]
    }
}

/// The transformer of `stack`, its own or that of its item.
pub(super) fn transformer(stack: &Stack) -> Option<String> {
    let name = match stack.patch("block_transformer") {
        Some(Some(Tag::String(name))) => name.to_string_lossy().to_string(),
        Some(Some(_) | None) => return None,
        None => stack.kind.item.defaults().block_transformer?.to_owned(),
    };
    match name.contains(':') {
        true => Some(name),
        false => Some(format!("minecraft:{name}")),
    }
}

fn face_of(face: Face) -> Direction {
    match face {
        Face::Down => Direction::Down,
        Face::Up => Direction::Up,
        Face::North => Direction::North,
        Face::South => Direction::South,
        Face::West => Direction::West,
        Face::East => Direction::East,
    }
}

fn face_name(face: Direction) -> &'static str {
    match face {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

/// A block about to be changed by an entry of a transformer.
struct Change {
    entry: &'static Transform,
    pos: [i32; 3],
    face: Direction,
    old: BlockState,
    new: BlockState,
}

impl Game {
    /// What the transformer `name` makes of the block at `pos` clicked on `face`: the first of
    /// its entries which takes the face and has a rule for the block.
    fn change(&mut self, name: &str, pos @ [x, y, z]: [i32; 3], face: Direction) -> Option<Change> {
        let old = self.chunks.block_state(x, y, z)?;
        let entries = TRANSFORMERS.get(name)?;
        let heights = [self.min_y(), self.max_y()];
        let random = &mut self.loot.level;
        let seen = Seen(&self.chunks, heights);
        let taken = entries.iter().filter(|entry| {
            let refused = entry.disallowed.iter().any(|no| no == face_name(face));
            !refused
        });
        let (entry, new) = taken
            .filter_map(|entry| Some((entry, entry.provider.state(&seen, random, pos)?)))
            .next()?;
        Some(Change {
            entry,
            pos,
            face,
            old,
            new,
        })
    }

    /// The drops of the entry's loot table, before the block changes.
    fn change_drops(&mut self, change: &Change, tool: &Stack) {
        let Some(name) = &change.entry.loot else {
            return;
        };
        let Ok(table) = TABLES.get(name) else {
            log::warn!("What the loot table {name} gives is lost");
            return;
        };
        let context = Context {
            block_state: Some(change.old),
            tool: Some(Tool {
                item: tool.kind.item,
                enchantments: &[],
            }),
            ..Context::default()
        };
        let drops = table.roll(&context, &mut self.loot.level);
        let [x, y, z] = change.pos;
        let pos = BlockPos { x, y, z };
        for drop in drops {
            let components = drop.components().map(Tag::Compound);
            let stack = crafting::stack(drop.item, drop.count, components.as_ref());
            if change.entry.from_face {
                self.pop_from_face(pos, change.face, stack);
            } else if self.block_drops() {
                self.pop_resource(pos, stack);
            }
        }
    }

    /// Writes the block and says so to all but `by`, who has played it already.
    fn change_block_of(&mut self, change: &Change, by: Option<i32>) {
        let Change {
            entry,
            pos,
            old,
            mut new,
            ..
        } = *change;
        if entry.shaped {
            new = self.chunks.shaped_by_neighbors(pos, new);
        }
        // The other half of a copper chest follows by itself, as its neighbour changes.
        self.chunks.change_block(pos, new, UPDATE_ALL);
        if let Some(sound) = entry.sound {
            let centre = pos.map(|c| f64::from(c) + 0.5);
            self.play_sound(by, centre, sound, BLOCKS_SOURCE, 1.0, 1.0);
        }
        if let Some(event) = entry.particle {
            self.level_event_except(by, event, pos, 0);
            if let Some(other) = entry.copper_chest.then(|| other_half(pos, old)).flatten() {
                self.level_event_except(by, event, other, 0);
            }
        }
    }

    /// `Item.useOn` of the stack in `slot` on the block clicked: false if it does nothing to it.
    pub(super) fn transform(&mut self, id: i32, click: Click, slot: usize) -> bool {
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let inventory = playing.player.inventory();
        let Some(Slot::Stack(stack)) = inventory.slots.get(slot) else {
            return false;
        };
        let Some(name) = transformer(stack) else {
            return false;
        };
        // `playerHasBlockingItemUseIntent`: a shield in the other hand comes first.
        let shield = matches!(&inventory.slots[OFFHAND], Slot::Stack(held)
            if Shield::of(held).is_some());
        if !click.offhand && shield && !playing.body.data.flag(SHIFT) {
            return false;
        }
        let tool = stack.clone();
        let BlockPos { x, y, z } = click.pos;
        let Some(change) = self.change(&name, [x, y, z], face_of(click.face)) else {
            return false;
        };
        self.change_drops(&change, &tool);
        if tool.kind.stackable {
            if change.entry.consume {
                self.take_one_of(id, slot);
            }
        } else if change.entry.damage > 0 {
            self.damage_item(id, slot, change.entry.damage);
        }
        self.change_block_of(&change, Some(id));
        self.swing_arm(id, click.offhand);
        true
    }

    /// `consume(1, player)`: nothing of a creative player's.
    fn take_one_of(&mut self, id: i32, slot: usize) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if !playing.player.abilities.instabuild {
            playing.player.inventory_mut().take_one(slot);
            playing.send_slots(&[slot]);
        }
    }

    /// `HoneycombItem.useOn`: false if the block takes no wax.
    pub(super) fn wax(&mut self, id: i32, click: Click, slot: usize) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let Some(change) = self.change(HONEYCOMB, [x, y, z], face_of(click.face)) else {
            return false;
        };
        self.take_one_of(id, slot);
        // `HoneycombItem.useOn` has its own order: the particles, then the sound, and both
        // again for the other half of a double chest, the sound still at the one clicked.
        let other = other_half(change.pos, change.old);
        self.chunks.change_block(change.pos, change.new, UPDATE_ALL);
        let centre = change.pos.map(|c| f64::from(c) + 0.5);
        for at in [Some(change.pos), other].into_iter().flatten() {
            if let Some(event) = change.entry.particle {
                self.level_event_except(Some(id), event, at, 0);
            }
            if let Some(sound) = change.entry.sound {
                self.play_sound(Some(id), centre, sound, BLOCKS_SOURCE, 1.0, 1.0);
            }
        }
        self.swing_arm(id, click.offhand);
        true
    }

    /// `PotionItem.useOn`, of every kind of potion: water wets dirt, from any face but the
    /// bottom. False for anything else.
    pub(super) fn pour_mud(&mut self, id: i32, click: Click, slot: usize) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return false;
        };
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let Some(Slot::Stack(stack)) = playing.player.inventory().slots.get(slot).cloned() else {
            return false;
        };
        if !is_water(&stack)
            || matches!(click.face, Face::Down)
            || !has_tag(state.block(), "minecraft:convertible_to_mud")
        {
            return false;
        }
        let at = [x, y, z].map(|c| f64::from(c) + 0.5);
        let splash = i32::from(SoundEvent::ENTITY_GENERIC_SPLASH.id());
        self.play_sound(None, at, splash, BLOCKS_SOURCE, 1.0, 1.0);
        if !self.consume_leaving_remainder(id, slot, &stack) {
            return false;
        }
        for _ in 0..5 {
            let random = &mut self.loot.level;
            let drop = [
                f64::from(x) + random.next_double(),
                f64::from(y + 1),
                f64::from(z) + random.next_double(),
            ];
            self.send_particles(ParticleType::SPLASH, drop, [0.0; 3], 1.0, 1);
        }
        let empty = i32::from(SoundEvent::ITEM_BOTTLE_EMPTY.id());
        self.play_sound(None, at, empty, BLOCKS_SOURCE, 1.0, 1.0);
        self.chunks
            .change_block([x, y, z], Block::MUD.default_state(), UPDATE_ALL);
        self.swing_arm(id, click.offhand);
        true
    }

    /// One less of `stack`, held in `slot`, and what `use_remainder` leaves of it: nothing
    /// changes for a creative player. False if nothing could be taken.
    fn consume_leaving_remainder(&mut self, id: i32, slot: usize, stack: &Stack) -> bool {
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        if playing.player.abilities.instabuild {
            return true;
        }
        let selected = playing.player.selected_slot.into();
        let inventory = playing.player.inventory_mut();
        if !inventory.take_one(slot) {
            return false;
        }
        let mut changed = vec![slot];
        if let Some(mut left) = remainder(stack) {
            // As what is eaten leaves: it costs what a crafted result does.
            inventory.built += left.kind.weight;
            inventory.adopt(&mut left);
            if inventory.slots[slot] == Slot::Empty {
                inventory.fill(slot, left);
            } else {
                let added = inventory.add(&mut left, selected, false);
                changed.extend(added.unwrap_or_default());
                if left.count > 0 {
                    playing.drop_item(left, false);
                }
            }
        }
        playing.send_slots(&changed);
        // What found no room is thrown out.
        self.spawn_tosses(id);
        true
    }

    /// `TransformBlockDispenseBehavior` of honeycomb, on the block in front.
    pub(super) fn wax_from_dispenser(&mut self, pos: [i32; 3], facing: Direction) -> bool {
        let Some(change) = self.change(HONEYCOMB, facing.from(pos), facing.opposite()) else {
            return false;
        };
        self.change_block_of(&change, None);
        true
    }
}

/// The other half of a double chest at `pos`.
fn other_half(pos: [i32; 3], state: BlockState) -> Option<[i32; 3]> {
    let (kind, towards) = connected(state)?;
    (kind != properties::Type::Single).then(|| towards.from(pos))
}

#[cfg(test)]
mod tests;
