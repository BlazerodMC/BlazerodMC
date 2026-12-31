//! What is done to a sheep and what it does to the world: shearing and dyeing by hand
//! (`Sheep.mobInteract`), the grass it eats, and the colour of a lamb.

use blazerod_data::{Block, EntityType, Item, SoundEvent};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::arrows::meets;
use super::super::drops::DEFAULT_PICKUP_DELAY;
use super::super::place::BLOCKS_SOURCE;
use crate::collision::{BlockView, Bounds};
use crate::crafting::{craft, dye_of};
use crate::entities::Entity;
use crate::inventory::{Slot, Stack, item_tagged};
use crate::loot::{Context, Tool};
use crate::mob::{Graze, Mob, tagged};
use crate::sign::COLORS;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

/// `EntityEvent` of a sheep putting its head down.
const EATS: i8 = 10;
/// `LevelEvent.PARTICLES_DESTROY_BLOCK`.
const DESTROYED: i32 = 2001;
const PLAYERS_SOURCE: i32 = 7;

impl Game {
    /// What shears or a dye do to the sheep `target`, held by `id`. Whether that was what was
    /// done with the hand: nothing else is tried then.
    pub(super) fn tend_wool(&mut self, id: i32, target: i32, offhand: bool, stack: &Stack) -> bool {
        let Some(mob) = self.entities.store.get::<Mob>(target) else {
            return false;
        };
        let bogged = mob.species.kind == EntityType::BOGGED;
        if bogged && stack.kind.item == Item::SHEARS && !mob.shorn() {
            self.shear(id, target, offhand, stack);
            return true;
        }
        if !mob.species.wool {
            return false;
        }
        if stack.kind.item == Item::SHEARS {
            if !mob.shorn() && !mob.baby() {
                self.shear(id, target, offhand, stack);
            }
            return true;
        }
        if !item_tagged(stack.kind.item, "minecraft:sheep_wool_dyes") || mob.shorn() {
            return false;
        }
        let worn = mob.color();
        let color = dye_of(stack).filter(|&color| color != worn);
        if let Some(color) = color {
            self.dye(id, target, offhand, color);
        }
        true
    }

    fn shear(&mut self, id: i32, target: i32, offhand: bool, tool: &Stack) {
        self.shear_off(target, tool, PLAYERS_SOURCE);
        let slot = self
            .players
            .get(&id)
            .map(|playing| playing.hand_slot(offhand));
        if let Some(slot) = slot {
            self.damage_item(id, slot, 1);
        }
        // The client leaves the swing to the server.
        self.swing_arm_of_all(id, offhand);
    }

    /// `Shearable.shear` of the first sheep in the cell `cell` which is ready for it, by a
    /// dispenser. False if there is none.
    pub(in crate::game) fn shear_in_cell(&mut self, cell: [i32; 3], tool: &Stack) -> bool {
        let space = Bounds {
            min: cell.map(f64::from),
            max: cell.map(|c| f64::from(c) + 1.0),
        };
        // A creature reaches into the cell from the sections around.
        let section = |by: i32| cell.map(|c| c.saturating_add(by) >> 4);
        let ready = |_, entity: &Entity| match entity {
            Entity::Mob(mob) => {
                let shearable = mob.species.wool || mob.species.kind == EntityType::BOGGED;
                let fleece = shearable && !mob.shorn() && !mob.baby();
                let there = meets(entity.body().bounds(), space);
                fleece && !entity.removed() && !mob.dead() && there
            }
            _ => false,
        };
        let mut found = Vec::new();
        let store = &self.entities.store;
        store.find(section(-2), section(2), None, ready, &mut found);
        let Some(target) = found.first().map(|&at| store.entry(at).entity.id()) else {
            return false;
        };
        self.shear_off(target, tool, BLOCKS_SOURCE);
        true
    }

    /// `Shearable.shear`: the fleece of a sheep, or the mushrooms of a bogged.
    fn shear_off(&mut self, target: i32, tool: &Stack, source: i32) {
        match self.mobs().get(target).map(|mob| mob.species.kind) {
            Some(EntityType::BOGGED) => self.shear_mushrooms(target, tool, source),
            _ => self.shear_fleece(target, tool, source),
        }
    }

    /// The mushrooms fall from over its head.
    fn shear_mushrooms(&mut self, target: i32, tool: &Stack, source: i32) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(target) else {
            return;
        };
        mob.set_shorn(true);
        let [x, y, z] = mob.position;
        let height = f64::from(mob.dimensions()[1]);
        let sound = i32::from(SoundEvent::ENTITY_BOGGED_SHEAR.id());
        self.play_entity_sound(None, target, [x, y, z], sound, source, 1.0, 1.0);
        let context = Context {
            tool: Some(Tool {
                item: tool.kind.item,
                enchantments: &[],
            }),
            this_entity: true,
            ..Context::default()
        };
        let table = "minecraft:shearing/bogged";
        for stack in self.roll_entity_loot(table, Some(table), &context) {
            let mut item = self.new_item([x, y + height, z], stack);
            item.pickup_delay = DEFAULT_PICKUP_DELAY;
            self.add_item(item);
        }
    }

    fn shear_fleece(&mut self, target: i32, tool: &Stack, source: i32) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(target) else {
            return;
        };
        mob.set_shorn(true);
        let (position, volume) = (mob.position, 1.0);
        let table = format!(
            "minecraft:shearing/sheep/{}",
            COLORS[usize::from(mob.color())]
        );
        let sound = i32::from(SoundEvent::ENTITY_SHEEP_SHEAR.id());
        self.play_entity_sound(None, target, position, sound, source, volume, 1.0);
        let context = Context {
            tool: Some(Tool {
                item: tool.kind.item,
                enchantments: &[],
            }),
            this_entity: true,
            ..Context::default()
        };
        let [x, y, z] = position;
        // `shearing/sheep` only names the table of each colour, which draws from its sequence.
        for stack in self.roll_entity_loot(&table, Some("minecraft:shearing/sheep"), &context) {
            // Each on its own, one block up, thrown a little aside.
            for _ in 0..stack.count {
                let mut single = stack.clone();
                single.count = 1;
                let mut item = self.new_item([x, y + 1.0, z], single);
                item.pickup_delay = DEFAULT_PICKUP_DELAY;
                if let Some(mob) = self.entities.store.get_mut::<Mob>(target) {
                    let random = &mut mob.ai.random;
                    let aside = (random.next_float() - random.next_float()) * 0.1;
                    let up = random.next_float() * 0.05;
                    let across = (random.next_float() - random.next_float()) * 0.1;
                    for (speed, add) in item.body.velocity.iter_mut().zip([aside, up, across]) {
                        *speed += f64::from(add);
                    }
                }
                self.add_item(item);
            }
        }
    }

    fn dye(&mut self, id: i32, target: i32, offhand: bool, color: u8) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(target) else {
            return;
        };
        mob.set_color(color);
        let at = mob.position;
        // The dyer's client plays it itself.
        let sound = i32::from(SoundEvent::ITEM_DYE_USE.id());
        self.play_entity_sound(Some(id), target, at, sound, PLAYERS_SOURCE, 1.0, 1.0);
        let slot = self
            .players
            .get(&id)
            .map(|playing| playing.hand_slot(offhand));
        if let Some(slot) = slot {
            self.use_up(id, slot);
        }
        self.swing_arm(id, offhand);
    }

    /// What the ticks of the creatures asked about grass.
    pub(in crate::game) fn graze_mobs(&mut self) {
        let asked: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.graze.is_some())
            .map(|mob| mob.id)
            .collect();
        for id in asked {
            let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
                continue;
            };
            let at = mob.position.map(|c| c.floor() as i32);
            match mob.graze.take() {
                Some(Graze::Started) => {
                    let event = EntityEvent {
                        entity_id: id,
                        event: EATS,
                    };
                    self.send_to_viewers(id, &Clientbound::EntityEvent(event));
                }
                Some(Graze::Bite) => self.bite(id, at),
                None => {}
            }
        }
    }

    /// The plant in the cell of the sheep `id` goes, else the grass under it turns to dirt.
    /// Without `mob_griefing` it eats and the world stays.
    fn bite(&mut self, id: i32, [x, y, z]: [i32; 3]) {
        let griefs = self.game_rules.values.mob_griefing;
        let here = self.chunks.block_state(x, y, z);
        let under = self.chunks.block_state(x, y - 1, z);
        let plant = here.filter(|state| tagged(state.block(), "minecraft:edible_for_sheep"));
        if let Some(state) = plant {
            if griefs {
                self.level_event(DESTROYED, [x, y, z], i32::from(state.id()));
                let air = Block::AIR.default_state();
                self.chunks.change_block([x, y, z], air, UPDATE_ALL);
            }
        } else if under.is_some_and(|state| state.block() == Block::GRASS_BLOCK) {
            if griefs {
                let grass = i32::from(Block::GRASS_BLOCK.default_state().id());
                self.level_event(DESTROYED, [x, y - 1, z], grass);
                let dirt = Block::DIRT.default_state();
                self.chunks
                    .change_block([x, y - 1, z], dirt, UPDATE_CLIENTS);
            }
        } else {
            return;
        }
        if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
            mob.ate();
        }
    }

    /// `DyeColor.getMixedColor`: what the two dyes craft together, else either.
    pub(in crate::game) fn mixed_color(&mut self, first: u8, second: u8) -> u8 {
        let dye = |color: u8| {
            let name = format!("minecraft:{}_dye", COLORS[usize::from(color)]);
            Item::from_name(&name).map(|item| Slot::Stack(Stack::plain(item, 1)))
        };
        let crafted = dye(first).zip(dye(second)).and_then(|(one, other)| {
            let grid = [one, other];
            let made = craft(2, &grid)?.result().kind.item;
            let name = made.name().strip_suffix("_dye")?;
            color_named(name.trim_start_matches("minecraft:"))
        });
        crafted.unwrap_or_else(|| {
            if self.entities.random.next_bool() {
                first
            } else {
                second
            }
        })
    }
}

fn color_named(name: &str) -> Option<u8> {
    let at = COLORS.iter().position(|&color| color == name)?;
    u8::try_from(at).ok()
}

#[cfg(test)]
mod tests;
