//! What comes of a creature's crossbow ([`crate::mob::crossbow`]): the draw is heard, an arrow
//! or a rocket goes in, and it is shot at a player (`CrossbowAttackMob.performCrossbowAttack`).

use blazerod_data::{EntityType, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_protocol::play::entity::EquipmentSlot;
use blazerod_worldgen::random::RandomSource;

use crate::arrow::{Arrow, Pickup, spread};
use crate::entities::Entity;
use crate::game::Game;
use crate::game::arrows::is_arrow;
use crate::game::buckets::view;
use crate::game::combat::enchanted::enchanted;
use crate::game::crossbow::{
    charge, draw_sounds, fan, is_rocket, ready_to_load, shot_pitch, turned, unload,
};
use crate::game::eating::PLAYERS_SOURCE;
use crate::game::wear::worn;
use crate::inventory::{Slot, Stack, read_slot};
use crate::mob::Mob;
use crate::mob::crossbow::News;
use crate::rocket::Rocket;
use crate::tool;

/// The speed of what a creature shoots out of a crossbow (`Piglin.performRangedAttack`).
const POWER: f32 = 1.6;
/// `LivingEntity.entityEventForEquipmentBreak` of the main hand.
const HAND_BROKE: i8 = 47;
const INTANGIBLE: &str = "intangible_projectile";

impl Game {
    pub(super) fn crossbow_news(&mut self, id: i32, news: News) {
        let Some(crossbow) = self.mobs().get(id).and_then(Mob::crossbow_held) else {
            return;
        };
        match news {
            News::Draws(held) => {
                // As a player's, whoever draws.
                for sound in draw_sounds(&crossbow, held) {
                    self.crossbow_sound(id, sound, PLAYERS_SOURCE, (0.5, 1.0));
                }
                if ready_to_load(&crossbow, held) {
                    self.load_for_creature(id, &crossbow);
                }
            }
            News::Shoot(player) => self.creature_shoots(id, player, &crossbow),
        }
    }

    /// `Level.playSound` where the creature is, which is heard from a silent one too.
    fn crossbow_sound(&mut self, id: i32, sound: SoundEvent, source: i32, loud: (f32, f32)) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (at, (volume, pitch)) = (mob.position, loud);
        self.play_sound(None, at, i32::from(sound.id()), source, volume, pitch);
    }

    fn own_source(&self, id: i32) -> i32 {
        let mob = self.mobs().get(id);
        mob.map_or(PLAYERS_SOURCE, |mob| mob.species.category.sound_source())
    }

    /// The creature holds `crossbow` now.
    fn hand_over(&mut self, id: i32, crossbow: &Stack) {
        if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
            mob.set_worn("mainhand", Some(crossbow.entry()));
        }
        self.show_hand(id);
    }

    /// `Monster.getProjectile` and `ProjectileWeaponItem.draw`: what its other hand holds goes
    /// in, else an arrow out of nowhere.
    fn load_for_creature(&mut self, id: i32, crossbow: &Stack) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let other = match mob.tag("equipment") {
            Some(Tag::Compound(all)) => all.get("offhand").map(read_slot),
            _ => None,
        };
        let held = match other {
            Some(Slot::Stack(stack)) if is_arrow(&stack) || is_rocket(&stack) => Some(stack),
            _ => None,
        };
        let arrow = || Stack::plain(Item::ARROW, 1);
        let ammunition = held.clone().unwrap_or_else(arrow);
        let endless = tool::enchantment(Some(crossbow), "minecraft:infinity") > 0
            && ammunition.kind.item == Item::ARROW;
        let ammunition = if endless {
            ammunition.with_component(INTANGIBLE, Some(Tag::Compound(Compound::new())))
        } else {
            if let Some(held) = held {
                let left = (held.count > 1).then(|| held.with_count(held.count - 1).entry());
                if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
                    mob.set_offhand(left);
                }
                self.show_worn(id, "offhand", EquipmentSlot::OffHand);
            }
            ammunition
        };
        let list = charge(crossbow, &ammunition);
        self.hand_over(
            id,
            &crossbow.with_component("charged_projectiles", Some(list)),
        );
        let pitch = 1.0 / (self.entities.random.next_float() * 0.5 + 1.0) + 0.2;
        let source = self.own_source(id);
        self.crossbow_sound(
            id,
            SoundEvent::ITEM_CROSSBOW_LOADING_END,
            source,
            (1.0, pitch),
        );
    }

    /// `CrossbowItem.performShooting` at `player`, less exact the easier the difficulty.
    fn creature_shoots(&mut self, id: i32, player: i32, crossbow: &Stack) {
        let (shots, emptied) = unload(crossbow);
        if shots.is_empty() {
            return;
        }
        self.hand_over(id, &emptied);
        let Some(playing) = self.players.get(&player) else {
            return;
        };
        let [tx, ty, tz] = playing.player.position;
        let third = f64::from(playing.size().height) / 3.0;
        let uncertainty = (14 - self.rules.difficulty as i32 * 4) as f32;
        // The arrows remember the crossbow without what is in it.
        let weapon = crossbow.with_component("charged_projectiles", None);
        let angles: Vec<f32> = fan(&weapon, shots.len()).collect();
        for (index, (ammunition, angle)) in shots.into_iter().zip(angles).enumerate() {
            let Some(mob) = self.mobs().get(id) else {
                return;
            };
            let [x, y, z] = mob.position;
            let rocket = is_rocket(&ammunition);
            let below = if rocket { 0.15_f32 } else { 0.1 };
            let from = [x, y + mob.eye_height() - f64::from(below), z];
            let (owner, body_up) = (mob.uuid, view(mob.yaw, mob.pitch - 90.0));
            let [east, south] = [tx - x, tz - z];
            let lob = (east * east + south * south).sqrt() * f64::from(0.2_f32);
            let aim = aside([east, ty + third - from[1] + lob, south], body_up, angle);
            let tangible = !ammunition.has_component(INTANGIBLE);
            let loose = ammunition.with_component(INTANGIBLE, None).with_count(1);
            let uuid = self.random_uuid();
            self.last_entity_id += 1;
            let entity = self.last_entity_id;
            let shot = if rocket {
                let random = &mut self.entities.random;
                let mut rocket = Rocket::new(entity, uuid, from, loose, random);
                rocket.shoot(spread(aim, POWER, uncertainty, random));
                (rocket.owner, rocket.owner_id) = (Some(owner), id);
                Entity::from(rocket)
            } else {
                let mut arrow = Arrow::new(entity, uuid, from, loose);
                arrow.shoot_along(aim, POWER, uncertainty, &mut self.entities.random);
                (arrow.dirty, arrow.crossbow) = (true, true);
                // Only a player's arrow may be picked up; one which cost nothing, in creative.
                arrow.pickup = match tangible {
                    true => Pickup::Disallowed,
                    false => Pickup::CreativeOnly,
                };
                arrow.fired_from(weapon.clone());
                let by = EntityType::PLAYER;
                let piercing = "minecraft:projectile_piercing";
                let pierce = enchanted(Some(&weapon), piercing, None, by, 0.0);
                arrow.pierce = pierce.clamp(0.0, f32::from(i8::MAX)) as u8;
                (arrow.owner, arrow.owner_id) = (Some(owner), id);
                Entity::from(arrow)
            };
            let pitch = shot_pitch(index, &mut self.entities.random);
            let source = self.own_source(id);
            self.crossbow_sound(id, SoundEvent::ITEM_CROSSBOW_SHOOT, source, (1.0, pitch));
            self.add_entity(shot);
            if !self.wear_crossbow(id, if rocket { 3 } else { 1 }) {
                return;
            }
        }
    }

    /// `hurtAndBreak` of the crossbow in the creature's hand. False once it is no more.
    fn wear_crossbow(&mut self, id: i32, amount: i32) -> bool {
        let Some(crossbow) = self.mobs().get(id).and_then(Mob::crossbow_held) else {
            return false;
        };
        let Some(after) = worn(&crossbow, amount, &mut self.loot.level) else {
            return true;
        };
        if after.count > 0 {
            self.hand_over(id, &after);
            return true;
        }
        // Heard and seen to break from the stack which the client still has.
        let packet = Clientbound::EntityEvent(EntityEvent {
            entity_id: id,
            event: HAND_BROKE,
        });
        self.send_to_viewers(id, &packet);
        if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
            mob.set_worn("mainhand", None);
        }
        self.show_hand(id);
        false
    }
}

/// `CrossbowItem.getProjectileShotVector`: `way`, of length 1, turned by `degrees` aside.
fn aside([x, y, z]: [f64; 3], body_up: [f64; 3], degrees: f32) -> [f64; 3] {
    let length = (x * x + y * y + z * z).sqrt().max(f64::MIN_POSITIVE);
    let way = [x / length, y / length, z / length];
    let cross =
        |[a, b, c]: [f64; 3], [d, e, f]: [f64; 3]| [b * f - c * e, c * d - a * f, a * e - b * d];
    let mut right = cross(way, [0.0, 1.0, 0.0]);
    // Straight up or down, its own up says where the side is.
    if right.iter().map(|c| c * c).sum::<f64>() <= 1.0e-7 {
        right = cross(way, body_up);
    }
    let length = right.iter().map(|c| c * c).sum::<f64>().sqrt();
    let right = right.map(|c| c / length.max(f64::MIN_POSITIVE));
    turned(way, cross(right, way), degrees)
}

#[cfg(test)]
mod tests;
