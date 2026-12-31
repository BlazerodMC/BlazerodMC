//! Firework rockets: used on a block (`FireworkRocketItem.useOn`), heard as they leave, and going
//! off with a blast which hurts (`FireworkRocketEntity`).

use blazerod_data::SoundEvent;
use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_text::Text;

use std::sync::Arc;

use super::Game;
use super::damage::{Placed, Through};
use super::equipment::for_others;
use super::movement::View;
use super::place::{Click, towards};
use crate::block::redstone::OTHER_ON_TARGET;
use crate::collision::Bounds;
use crate::entities::{Entity, section};
use crate::inventory::{Slot, wire_stack};
use crate::raycast::clip_colliders;
use crate::rocket::{Rocket, SIZE};
use crate::thrown::Struck;

/// `SoundSource.AMBIENT`.
const AMBIENT_SOURCE: i32 = 8;
/// `FireworkRocketEntity.DATA_ID_FIREWORKS_ITEM` and `DATA_SHOT_AT_ANGLE`.
const DATA_ITEM: u8 = 8;
const DATA_SHOT: u8 = 10;
/// The entity event at which the client draws the blasts.
const BURST: i8 = 17;
/// How far off the clicked face a rocket starts (`ROCKET_PLACEMENT_OFFSET`).
const OFF_FACE: f64 = 0.15;
/// How far a blast reaches.
const RADIUS: f64 = 5.0;

pub(super) fn data(rocket: &Rocket) -> Vec<(u8, EntityValue<'static>)> {
    let stack = for_others(&Arc::new(wire_stack(&rocket.stack)));
    let item = EntityValue::ItemStack(Arc::unwrap_or_clone(stack));
    let mut values = vec![(DATA_ITEM, item)];
    if rocket.shot {
        values.push((DATA_SHOT, EntityValue::Boolean(true)));
    }
    values
}

/// What one blast hurts: a player or a creature, and where it stands.
#[derive(Clone, Copy)]
struct Near {
    id: i32,
    player: bool,
    position: [f64; 3],
    height: f64,
}

impl Game {
    /// The rocket in the hand, used on a block: it rises from where the block was clicked.
    pub(super) fn rocket_on_block(&mut self, id: i32, click: Click, slot: usize) -> bool {
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let consumes = !playing.player.abilities.instabuild;
        let owner = playing.uuid;
        let inventory = playing.player.inventory();
        let Slot::Stack(stack) = &inventory.slots[slot] else {
            return false;
        };
        let one = stack.with_count(1);
        if consumes {
            if !playing.player.inventory_mut().take_one(slot) {
                return false;
            }
            playing.send_slots(&[slot]);
        }
        let face = towards(click.face).from([0; 3]);
        let pos = [click.pos.x, click.pos.y, click.pos.z];
        let at = [0, 1, 2].map(|a| {
            let clicked = f64::from(pos[a]) + f64::from(click.cursor[a]);
            clicked + f64::from(face[a]) * OFF_FACE
        });
        self.last_entity_id += 1;
        let entity = self.last_entity_id;
        let uuid = self.random_uuid();
        let mut rocket = Rocket::new(entity, uuid, at, one, &mut self.entities.random);
        (rocket.owner, rocket.owner_id) = (Some(owner), id);
        self.add_entity(rocket);
        true
    }

    /// What the rocket at the place `at` has to say: it left, it met something or its time is
    /// over. False if it is not a rocket.
    pub(super) fn rocket_event(&mut self, at: usize) -> bool {
        let Some(rocket) = self.entities.store.at_mut::<Rocket>(at) else {
            return false;
        };
        let position = rocket.position;
        let (first, spent) = (rocket.life == 1, rocket.spent());
        let (struck, blasts) = (rocket.struck.take(), rocket.blasts());
        let silent = rocket.tag("Silent").and_then(blazerod_nbt::Tag::as_int) == Some(1);
        let (id, owner) = (rocket.id, rocket.owner);
        if first && !silent {
            let sound = i32::from(SoundEvent::ENTITY_FIREWORK_ROCKET_LAUNCH.id());
            self.play_sound(None, position, sound, AMBIENT_SOURCE, 3.0, 1.0);
        }
        if let Some(Struck::Block(cell, face)) = struck {
            self.chunks
                .hit_target(cell, position, face, OTHER_ON_TARGET);
            self.chunks.projectile_hit_bell(cell, position, face);
            self.chunks.projectile_hit_leaf(cell);
        }
        let goes = match struck {
            Some(Struck::Entity(_)) => true,
            Some(Struck::Block(..)) => blasts > 0 || spent,
            None => spent,
        };
        if !goes {
            return true;
        }
        let event = EntityEvent {
            entity_id: id,
            event: BURST,
        };
        self.send_to_viewers(id, &Clientbound::EntityEvent(event));
        if blasts > 0 {
            self.blast(id, position, owner, blasts);
        }
        if let Some(rocket) = self.entities.store.get_mut::<Rocket>(id) {
            rocket.removed = true;
        }
        true
    }

    /// `dealExplosionDamage`: what is within 5 blocks and seen is hurt, less the farther it is.
    fn blast(&mut self, id: i32, center: [f64; 3], owner: Option<u128>, blasts: usize) {
        let amount = 5.0 + blasts as f32 * 2.0;
        let attacker = owner.and_then(|owner| {
            let mut players = self.players.iter();
            players
                .find(|(_, one)| one.uuid == owner)
                .map(|(&id, _)| id)
        });
        let Some(kind) = DAMAGE_TYPE.registry.id("minecraft:fireworks") else {
            return;
        };
        let name = self.entity_name(id);
        let name = name.unwrap_or_else(|| Text::translatable("entity.minecraft.firework_rocket"));
        for near in self.around_blast(center) {
            let squared: f64 = (0..3).map(|a| (near.position[a] - center[a]).powi(2)).sum();
            if squared > RADIUS * RADIUS {
                continue;
            }
            // Seen at its feet or at its middle.
            let view = View::new(&self.chunks);
            let seen = [0.0, 0.5].into_iter().any(|part| {
                let mut to = near.position;
                to[1] += near.height * part;
                clip_colliders(&view, center, to).is_none()
            });
            if !seen {
                continue;
            }
            let damage = amount * ((RADIUS - squared.sqrt()) / RADIUS).sqrt() as f32;
            // Whom it hurts is thrown away from the rocket.
            let away: [f64; 3] = std::array::from_fn(|a| near.position[a] - center[a]);
            if near.player {
                let through = Through {
                    id,
                    position: center,
                    velocity: away,
                    name: name.clone(),
                    knocks: false,
                    pierces: false,
                };
                self.damaged_by(near.id, kind, damage, attacker, Some(through));
            } else {
                let direct = Some((id, away));
                self.hurt_mob_from(near.id, kind, damage, attacker, direct, &Placed::default());
            }
        }
    }

    /// The players and the creatures whose box a blast at `center` reaches.
    fn around_blast(&self, center: [f64; 3]) -> Vec<Near> {
        let half = SIZE / 2.0;
        let area = Bounds {
            min: [
                center[0] - half - RADIUS,
                center[1] - RADIUS,
                center[2] - half - RADIUS,
            ],
            max: [
                center[0] + half + RADIUS,
                center[1] + SIZE + RADIUS,
                center[2] + half + RADIUS,
            ],
        };
        let reached = |b: Bounds| (0..3).all(|a| b.min[a] < area.max[a] && b.max[a] > area.min[a]);
        let mut ids: Vec<i32> = self.players.keys().copied().collect();
        ids.sort_unstable();
        let mut near: Vec<Near> = ids
            .into_iter()
            .filter_map(|id| {
                let playing = self.players.get(&id)?;
                let bounds = playing.bounds();
                reached(bounds).then(|| Near {
                    id,
                    player: true,
                    position: playing.player.position,
                    height: bounds.max[1] - bounds.min[1],
                })
            })
            .collect();
        // A creature is filed where its feet are.
        let [x, y, z] = area.min;
        let [a, b, c] = area.max;
        let store = &self.entities.store;
        let mut found = Vec::new();
        store.find(
            section([x - 2.0, y - 4.0, z - 2.0]),
            section([a + 2.0, b + 2.0, c + 2.0]),
            None,
            |_, entity| matches!(entity, Entity::Mob(mob) if !mob.dead() && reached(mob.bounds())),
            &mut found,
        );
        near.extend(
            found
                .iter()
                .filter_map(|&at| match &store.entry(at).entity {
                    Entity::Mob(mob) => {
                        let bounds = mob.bounds();
                        Some(Near {
                            id: mob.id,
                            player: false,
                            position: mob.position,
                            height: bounds.max[1] - bounds.min[1],
                        })
                    }
                    _ => None,
                }),
        );
        near
    }
}

#[cfg(test)]
mod tests;
