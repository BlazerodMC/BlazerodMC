//! `CauldronInteraction`: what the item of a hand does to a cauldron clicked with it.

use blazerod_data::synced::TAGS;
use blazerod_data::{
    Block, BlockState, DataComponentType, Fluid, Item, Potion, SoundEvent, properties,
};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::item::Value;
use blazerod_world::save::GameType;

use super::place::{BLOCKS_SOURCE, Click};
use super::{Game, SHIFT};
use crate::collision::BlockView;
use crate::fluid::Liquid;
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// What becomes of the item used.
enum Held {
    /// One of it is turned into this (`ItemUtils.createFilledResult`). `limited`: a creative
    /// player is not given a second one.
    Becomes { new: Stack, limited: bool },
    /// The stack changes where it is.
    Changed(Stack),
}

struct Interaction {
    cauldron: BlockState,
    held: Held,
    sound: Option<SoundEvent>,
}

/// A water cauldron with `level` layers; none left, an empty one.
fn water(level: u8) -> BlockState {
    let full = Block::WATER_CAULDRON.default_state();
    match level {
        0 => Block::CAULDRON.default_state(),
        _ => full.set(properties::LEVEL, level).unwrap_or(full),
    }
}

fn plain(name: &str) -> Option<Stack> {
    Item::from_name(name).map(|item| Stack::plain(item, 1))
}

/// A bottle of water (`PotionContents.createItemStack`).
pub(super) fn water_bottle() -> Option<Stack> {
    let item = Item::from_name("minecraft:potion")?;
    let mut contents = Compound::new();
    contents.insert("potion", Tag::String("minecraft:water".into()));
    let stack = Stack::plain(item, 1);
    Some(stack.with_component("potion_contents", Some(Tag::Compound(contents))))
}

/// `PotionContents.is(Potions.WATER)`: that potion, with no effect of its own.
pub(super) fn is_water(stack: &Stack) -> bool {
    let kind = DataComponentType::POTION_CONTENTS;
    let contents = stack.component("potion_contents");
    let Some(Value::Record(fields)) = contents.and_then(|tag| Value::from_nbt(kind, tag)) else {
        return false;
    };
    let water = Potion::from_name("minecraft:water").map(|potion| i32::from(potion.id()));
    matches!(fields.first(), Some(Some(Value::Int(id))) if Some(*id) == water)
        && matches!(fields.get(2), Some(Some(Value::List(effects))) if effects.is_empty())
}

fn dyeable(item: Item) -> bool {
    let tags = TAGS.iter().find(|t| t.registry == "minecraft:item");
    let dyed = tags.and_then(|t| {
        let tag = "minecraft:cauldron_can_remove_dye";
        t.tags.iter().find(|t| t.0 == tag)
    });
    dyed.is_some_and(|t| t.1.contains(&item.id()))
}

/// What the water of a cauldron washes off `stack`, leaving `level` less one.
fn wash(stack: &Stack, level: u8) -> Option<Interaction> {
    let item = stack.kind.item;
    let name = item.name();
    let held = if dyeable(item) {
        stack.patch("dyed_color")??;
        Held::Changed(stack.with_component("dyed_color", None))
    } else if name.ends_with("_banner") {
        let Some(Tag::List(layers)) = stack.component("banner_patterns") else {
            return None;
        };
        let (_, rest) = layers.split_last()?;
        // Without a layer it is the banner as it comes.
        let rest = (!rest.is_empty()).then(|| Tag::List(rest.to_vec()));
        let mut new = stack.with_component("banner_patterns", rest);
        new.count = 1;
        Held::Becomes {
            new,
            limited: false,
        }
    } else if name.ends_with("_shulker_box") {
        let mut raw = stack.kind.raw.clone();
        raw.insert("id", Tag::String("minecraft:shulker_box".into()));
        let item = Item::from_name("minecraft:shulker_box")?;
        Held::Becomes {
            new: Stack::new(item, 1, raw),
            limited: false,
        }
    } else {
        return None;
    };
    Some(Interaction {
        cauldron: water(level - 1),
        held,
        sound: None,
    })
}

/// The interaction of `stack` with the cauldron `state`, `None` if there is none.
fn interaction(state: BlockState, stack: &Stack) -> Option<Interaction> {
    let block = state.block();
    let level = state.get(properties::LEVEL).unwrap_or(0);
    let becomes = |new: Option<Stack>| new.map(|new| Held::Becomes { new, limited: true });
    let to = |cauldron, held, sound| {
        Some(Interaction {
            cauldron,
            held,
            sound: Some(sound),
        })
    };
    let empty = Block::CAULDRON.default_state();
    let emptied = || becomes(plain("minecraft:bucket"));
    match stack.kind.item.name() {
        "minecraft:water_bucket" => to(water(3), emptied()?, SoundEvent::ITEM_BUCKET_EMPTY),
        "minecraft:lava_bucket" => {
            let lava = Block::LAVA_CAULDRON.default_state();
            to(lava, emptied()?, SoundEvent::ITEM_BUCKET_EMPTY_LAVA)
        }
        "minecraft:powder_snow_bucket" => {
            let full = Block::POWDER_SNOW_CAULDRON.default_state();
            let full = full.set(properties::LEVEL, 3).unwrap_or(full);
            to(full, emptied()?, SoundEvent::ITEM_BUCKET_EMPTY_POWDER_SNOW)
        }
        "minecraft:bucket" => {
            let (filled, sound) = match block {
                Block::LAVA_CAULDRON => {
                    ("minecraft:lava_bucket", SoundEvent::ITEM_BUCKET_FILL_LAVA)
                }
                Block::WATER_CAULDRON if level == 3 => {
                    ("minecraft:water_bucket", SoundEvent::ITEM_BUCKET_FILL)
                }
                Block::POWDER_SNOW_CAULDRON if level == 3 => (
                    "minecraft:powder_snow_bucket",
                    SoundEvent::ITEM_BUCKET_FILL_POWDER_SNOW,
                ),
                _ => return None,
            };
            to(empty, becomes(plain(filled))?, sound)
        }
        "minecraft:glass_bottle" if block == Block::WATER_CAULDRON => {
            let held = becomes(water_bottle())?;
            to(
                water(level.checked_sub(1)?),
                held,
                SoundEvent::ITEM_BOTTLE_FILL,
            )
        }
        "minecraft:potion"
            if (block == Block::CAULDRON || block == Block::WATER_CAULDRON && level < 3)
                && is_water(stack) =>
        {
            let held = becomes(plain("minecraft:glass_bottle"))?;
            to(water(level + 1), held, SoundEvent::ITEM_BOTTLE_EMPTY)
        }
        _ if block == Block::WATER_CAULDRON && level > 0 => wash(stack, level),
        _ => None,
    }
}

impl Game {
    /// Whether the clicked block is a cauldron which takes the click.
    pub(super) fn use_cauldron(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let (Some(playing), Some(state)) =
            (self.players.get(&id), self.chunks.block_state(x, y, z))
        else {
            return false;
        };
        if state.block().interaction() != "AbstractCauldronBlock"
            || playing.player.game_mode == GameType::Spectator
        {
            return false;
        }
        let selected = usize::from(playing.player.selected_slot);
        let inventory = playing.player.inventory();
        let slot = if click.offhand { OFFHAND } else { selected };
        let Slot::Stack(stack) = &inventory.slots[slot] else {
            return false;
        };
        // Sneaking with something in a hand, as this one is, leaves the block alone.
        if playing.body.data.flag(SHIFT) {
            return false;
        }
        let Some(used) = interaction(state, stack) else {
            return false;
        };
        // Lava and powder snow are not poured under water (`isUnderWater`).
        let under_water = self
            .chunks
            .block_state(x, y + 1, z)
            .and_then(Liquid::of)
            .is_some_and(|liquid| liquid.fluid == Fluid::WATER);
        let into = used.cauldron.block();
        if under_water && (into == Block::LAVA_CAULDRON || into == Block::POWDER_SNOW_CAULDRON) {
            return true;
        }
        // The item first: a slot which may not change gets nothing from the cauldron.
        let changed = match used.held {
            Held::Becomes { new, limited } => self.filled(id, slot, new, limited),
            Held::Changed(mut new) => {
                let playing = self.players.get_mut(&id);
                playing.and_then(|playing| {
                    let inventory = playing.player.inventory_mut();
                    let weight = new.kind.weight;
                    // Only stacks which share their kind combine.
                    inventory.adopt(&mut new);
                    inventory.replace(slot, new).then(|| {
                        inventory.built += weight;
                        vec![slot]
                    })
                })
            }
        };
        if let Some(changed) = changed {
            self.chunks
                .change_block([x, y, z], used.cauldron, UPDATE_ALL);
            if let Some(sound) = used.sound {
                let at = [x, y, z].map(|c| f64::from(c) + 0.5);
                let sound = i32::from(sound.id());
                self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, 1.0);
            }
            self.swing_arm(id, click.offhand);
            self.spawn_tosses(id);
            if let Some(playing) = self.players.get_mut(&id) {
                playing.send_slots(&changed);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
