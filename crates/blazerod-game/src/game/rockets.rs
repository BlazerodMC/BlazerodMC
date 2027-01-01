//! Firework rockets: used on a block (`FireworkRocketItem.useOn`), heard as they leave, and going
//! off with a blast which hurts (`FireworkRocketEntity`). Used in a glide, it goes with the glider
//! and pushes them.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Item, SoundEvent};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_text::Text;

use std::sync::Arc;

use super::damage::{Placed, Through};
use super::entities::{listed, ticks};
use super::equipment::for_others;
use super::gliding::look;
use super::movement::View;
use super::place::{Click, towards};
use super::{Game, Playing};
use crate::block::redstone::OTHER_ON_TARGET;
use crate::collision::Bounds;
use crate::entities::{Entity, section};
use crate::inventory::{Slot, wire_stack};
use crate::raycast::clip_colliders;
use crate::rocket::{Rocket, SIZE};
use crate::thrown::Struck;
use blazerod_protocol::common::serverbound::MainHand;

/// `SoundSource.AMBIENT`.
const AMBIENT_SOURCE: i32 = 8;
/// `FireworkRocketEntity.DATA_ID_FIREWORKS_ITEM` and `DATA_SHOT_AT_ANGLE`.
const DATA_ITEM: u8 = 8;
const DATA_ATTACHED: u8 = 9;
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
    if let Some(glider) = rocket.attached {
        values.push((
            DATA_ATTACHED,
            EntityValue::OptionalUnsignedInt(Some(glider)),
        ));
    }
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
        // In a glide, the use of the item alone lights it.
        if playing.gliding() {
            return false;
        }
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

    /// The rocket of `slot`, used in a glide (`FireworkRocketItem.use`): it goes with the player.
    pub(super) fn rocket_in_glide(&mut self, id: i32, slot: usize) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let owner = playing.uuid;
        let at = playing.player.position;
        let Slot::Stack(stack) = &playing.player.inventory().slots[slot] else {
            return;
        };
        let (stack, one) = (stack.clone(), stack.with_count(1));
        if !playing.player.abilities.instabuild {
            if !playing.player.inventory_mut().take_one(slot) {
                playing.body.equipment.refresh();
                return;
            }
            playing.send_slots(&[slot]);
        }
        playing.start_cooldown(&stack);
        self.last_entity_id += 1;
        let entity = self.last_entity_id;
        let uuid = self.random_uuid();
        let mut rocket = Rocket::new(entity, uuid, at, one, &mut self.entities.random);
        (rocket.owner, rocket.owner_id) = (Some(owner), id);
        rocket.attached = Some(id);
        self.add_entity(rocket);
    }

    /// Before the tick of the entities: each rocket which goes with a glider is where they are
    /// now when it looks for whom it meets, as `FireworkRocketEntity.tick` moves it first.
    pub(super) fn push_gliders(&mut self) {
        let rockets = self.entities.store.of::<Rocket>();
        let ids: Vec<i32> = rockets
            .iter()
            .filter(|one| one.attached.is_some_and(|glider| glider != 0))
            .map(|one| one.id)
            .collect();
        for id in ids {
            let (chunks, tickets) = (&self.chunks, &self.tickets);
            let Some(at) = self.entities.store.index(id) else {
                continue;
            };
            let [x, _, z] = section(self.entities.store.entry(at).entity.body().position);
            if !ticks(chunks, tickets, [x, z]) {
                continue;
            }
            self.push_glider(at);
            let (chunks, tickets) = (&self.chunks, &self.tickets);
            self.entities
                .store
                .reindex(at, &|chunk| listed(chunks, tickets, chunk));
        }
    }

    /// A rocket which goes with a glider pushes them along their look and goes where their hand
    /// is (`FireworkRocketEntity.tick`).
    fn push_glider(&mut self, at: usize) {
        let Some(rocket) = self.entities.store.at_mut::<Rocket>(at) else {
            return;
        };
        let Some(glider) = rocket.attached else {
            return;
        };
        let playing = self.players.get_mut(&glider);
        let Some(playing) = playing.filter(|one| one.player.health > 0.0) else {
            rocket.attached = Some(0);
            return;
        };
        let mut hand = [0.0; 3];
        if playing.gliding() {
            let ahead = look(playing.player.yaw, playing.player.pitch);
            for (speed, ahead) in playing.body.velocity.iter_mut().zip(ahead) {
                *speed += ahead * 0.1 + (ahead * 1.5 - *speed) * 0.5;
            }
            // `getHandHoldingItemAngle`: half a block to the side of the hand which holds one.
            let holds = |playing: &mut Playing, offhand| {
                let held = playing.held(offhand);
                held.is_some_and(|one| one.kind.item == Item::FIREWORK_ROCKET)
            };
            let off_alone = holds(playing, true) && !holds(playing, false);
            let right = (playing.client.main_hand == MainHand::Right) != off_alone;
            let turned = playing.player.yaw + if right { 80.0 } else { -80.0 };
            hand = look(turned, 0.0).map(|side| side * 0.5);
        }
        rocket.position = std::array::from_fn(|a| playing.player.position[a] + hand[a]);
        rocket.velocity = playing.body.velocity;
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
        let (id, owner, glider) = (rocket.id, rocket.owner, rocket.attached);
        if first && !silent {
            let sound = i32::from(SoundEvent::ENTITY_FIREWORK_ROCKET_LAUNCH.id());
            self.play_sound(None, position, sound, AMBIENT_SOURCE, 3.0, 1.0);
        }
        // A breeze sends it back, unburst.
        if let Some(Struck::Entity(target)) = struck
            && self.deflects(target)
        {
            if let Some(rocket) = self.entities.store.get_mut::<Rocket>(id) {
                rocket.velocity = rocket.velocity.map(|v| v * -0.5);
                rocket.needs_sync = true;
            }
            return true;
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
            self.blast(id, position, owner, glider, blasts);
        }
        if let Some(rocket) = self.entities.store.get_mut::<Rocket>(id) {
            rocket.removed = true;
        }
        true
    }

    /// `dealExplosionDamage`: what is within 5 blocks and seen is hurt, less the farther it is.
    /// The glider it goes with takes all of it, however they stand.
    fn blast(
        &mut self,
        id: i32,
        center: [f64; 3],
        owner: Option<u128>,
        glider: Option<i32>,
        blasts: usize,
    ) {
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
        let through = |away| Through {
            id,
            position: center,
            velocity: away,
            name: name.clone(),
            knocks: false,
            pierces: false,
        };
        if let Some(glider) = glider.filter(|glider| self.players.contains_key(glider)) {
            let through = through([0.0; 3]);
            self.damaged_by(glider, kind, amount, attacker, Some(through));
        }
        for near in self.around_blast(center) {
            if Some(near.id) == glider {
                continue;
            }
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
                let through = through(away);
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
