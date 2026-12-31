//! What the world does to the items on the ground (`ItemEntity.hurtServer`): fire, lava and
//! cactus wear them out, and one which burns goes on burning until water.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::entities::ticks;
use super::hazards::{lava, liquid_over};
use super::movement::{View, cell};
use super::wear::resists;
use crate::item_entity::ItemEntity;

/// How long a fire block and lava set an item alight.
const FIRE_IGNITES: i32 = 160;
const LAVA_IGNITES: i32 = 300;
/// `SoundSource.NEUTRAL`.
const NEUTRAL: i32 = 6;

/// What the cells of an item hold.
#[derive(Default, Clone, Copy)]
struct Contact {
    /// The damage of the fire it is in.
    fire: Option<f32>,
    lava: bool,
    cactus: bool,
    water: bool,
    /// The cauldron or the powder snow which puts its fire out, and is spent by it.
    quench: Option<[i32; 3]>,
}

impl Game {
    /// Once a tick, after the items have moved. Nothing is listed while nothing touches one.
    pub(in crate::game) fn harm_items(&mut self) {
        let found: Vec<(i32, Contact)> = self
            .items()
            .iter()
            .filter(|item| !item.removed)
            .filter(|item| {
                let chunk = [0, 2].map(|a| (item.position[a].floor() as i32) >> 4);
                ticks(&self.chunks, &self.tickets, chunk)
            })
            .filter_map(|item| {
                let contact = self.contact(item);
                let harmed = contact.fire.is_some() || contact.lava || contact.cactus;
                let acts = harmed || item.fire > 0;
                acts.then_some((item.id, contact))
            })
            .collect();
        for (id, contact) in found {
            self.harm_item(id, contact);
        }
    }

    fn contact(&self, item: &ItemEntity) -> Contact {
        let view = View::new(&self.chunks);
        let bounds = item.bounds();
        let first = cell(bounds.min.map(|c| c + 1.0e-5));
        let last = cell(bounds.max.map(|c| c - 1.0e-5));
        let mut contact = Contact::default();
        for x in first[0]..=last[0] {
            for y in first[1]..=last[1] {
                for z in first[2]..=last[2] {
                    if let Some(liquid) = liquid_over(&view, [x, y, z], bounds.min[1]) {
                        contact.lava |= lava(liquid);
                        contact.water |= !lava(liquid);
                    }
                    match view.state([x, y, z]).block() {
                        Block::FIRE => contact.fire = contact.fire.or(Some(1.0)),
                        Block::SOUL_FIRE => contact.fire = Some(2.0),
                        Block::LAVA_CAULDRON => contact.lava = true,
                        Block::CACTUS => contact.cactus = true,
                        Block::WATER_CAULDRON
                        | Block::POWDER_SNOW_CAULDRON
                        | Block::POWDER_SNOW => contact.quench = Some([x, y, z]),
                        _ => {}
                    }
                }
            }
        }
        // Rain puts out what burns.
        let at = item.position.map(|c| c.floor() as i32);
        contact.water |= item.fire > 0 && self.is_raining_at(at);
        contact
    }

    fn harm_item(&mut self, id: i32, contact: Contact) {
        let random = &mut self.entities.random;
        let pitch = 2.0 + random.next_float() * 0.4;
        let Some(item) = self.entities.store.get_mut::<ItemEntity>(id) else {
            return;
        };
        let was_lit = item.fire > 0;
        let spared = item.tag("Invulnerable").and_then(Tag::as_int) == Some(1);
        // Whether it is gone.
        let deal = |item: &mut ItemEntity, kind: &str, damage: f32| {
            let kind = DAMAGE_TYPE.registry.id(kind);
            !spared && kind.is_some_and(|kind| !resists(&item.stack, kind) && item.hurt(damage))
        };
        let in_fire = DAMAGE_TYPE.registry.id("minecraft:in_fire");
        let immune = in_fire.is_some_and(|kind| resists(&item.stack, kind));
        let mut gone = false;
        let quenched = contact.quench.filter(|_| item.fire > 0);
        if (contact.water || quenched.is_some() || immune) && item.fire > 0 {
            item.fire = -1;
        }
        if item.fire > 0 {
            if item.fire % 20 == 0 && !contact.lava {
                gone |= deal(item, "minecraft:on_fire", 1.0);
            }
            item.fire -= 1;
            if item.fire == 0 {
                item.fire = -1;
            }
        }
        if contact.cactus && !gone {
            gone = deal(item, "minecraft:cactus", 1.0);
        }
        if let Some(damage) = contact.fire.filter(|_| !gone && !immune) {
            // `BaseFireBlock.fireIgnite`.
            if item.fire < 0 {
                item.fire += 1;
            }
            if item.fire >= 0 {
                item.fire = item.fire.max(FIRE_IGNITES);
            }
            gone = deal(item, "minecraft:in_fire", damage);
        }
        let mut hisses = false;
        if contact.lava && !gone && !immune {
            item.fire = item.fire.max(LAVA_IGNITES);
            gone = deal(item, "minecraft:lava", 4.0);
            // `shouldPlayLavaHurtSound`.
            hisses = !spared && (gone || item.ticks % 10 == 0);
        }
        item.dirty |= was_lit != (item.fire > 0);
        let at = item.position;
        let mut spilt = Vec::new();
        if gone {
            spilt = super::explosion::contents(&item.stack);
            item.removed = true;
        }
        if hisses {
            let sound = i32::from(SoundEvent::ENTITY_GENERIC_BURN.id());
            self.play_sound(None, at, sound, NEUTRAL, 0.4, pitch);
        }
        for stack in spilt {
            self.spawn_item(at, stack);
        }
        if let Some(cell) = quenched {
            self.lower_cauldron(cell);
            if self.game_rules.values.mob_griefing {
                self.melt_snow(cell);
            }
        }
    }
}

#[cfg(test)]
mod tests;
