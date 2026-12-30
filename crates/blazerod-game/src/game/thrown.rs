//! Snowballs and eggs: thrown by a use (`SnowballItem.use`, `EggItem.use`), broken by what they
//! meet. No chicken comes out of an egg yet, and the world border stops none.

use std::sync::Arc;

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, Item, SoundEvent};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_text::Text;
use blazerod_worldgen::random::RandomSource;

use super::damage::Through;
use super::eating::PLAYERS_SOURCE;
use super::equipment::for_others;
use super::{Game, posture};
use crate::arrow::{along_look, spread};
use crate::entities::{Entity, Of};
use crate::inventory::{item_tagged, wire_stack};
use crate::thrown::{Struck, Thrown, default_item, kind_of};

/// `SoundSource.NEUTRAL`.
const NEUTRAL_SOURCE: i32 = 6;
/// `ThrowableItemProjectile.DATA_ITEM_STACK`.
const DATA_ITEM: u8 = 8;
/// The entity event at which the client draws the pieces.
const BROKEN: i8 = 3;
/// The speed of a throw.
const POWER: f32 = 1.5;

/// What the client cannot know by itself: a stack which is not the plain default item.
pub(super) fn data(thrown: &Thrown) -> Vec<(u8, EntityValue<'static>)> {
    let plain = default_item(thrown.kind) == Some(thrown.stack.kind.item);
    if plain && !thrown.stack.has_patch() {
        return Vec::new();
    }
    let stack = for_others(&Arc::new(wire_stack(&thrown.stack)));
    vec![(
        DATA_ITEM,
        EntityValue::ItemStack(Arc::unwrap_or_clone(stack)),
    )]
}

impl Game {
    /// The thrown items in flight, in ID order.
    #[must_use]
    pub fn thrown(&self) -> Of<'_, Thrown> {
        self.entities.store.of()
    }

    /// The throw of the snowball or egg `id` has just used.
    pub(super) fn throw_item(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(offhand) = playing.throws.take() else {
            return;
        };
        let slot = playing.hand_slot(offhand);
        let Some(stack) = playing.held(offhand) else {
            return;
        };
        let Some(kind) = kind_of(stack.kind.item) else {
            return;
        };
        if !playing.player.abilities.instabuild {
            if !playing.player.inventory_mut().take_one(slot) {
                playing.body.equipment.refresh();
                return;
            }
            playing.send_slots(&[slot]);
        }
        let player = &playing.player;
        let at @ [x, y, z] = player.position;
        let eyes = y + f64::from(posture::size(playing.body.pose).1);
        let aim = along_look([player.yaw, player.pitch]);
        let moved = playing.known_movement;
        let lift = if player.on_ground { 0.0 } else { moved[1] };
        let owner = playing.uuid;
        let (sound, source) = match kind {
            EntityType::EGG => (SoundEvent::ENTITY_EGG_THROW, PLAYERS_SOURCE),
            _ => (SoundEvent::ENTITY_SNOWBALL_THROW, NEUTRAL_SOURCE),
        };
        let pitch = 0.4 / (self.entities.random.next_float() * 0.4 + 0.8);
        self.play_sound(None, at, i32::from(sound.id()), source, 0.5, pitch);
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let from = [x, eyes - f64::from(0.1_f32), z];
        let mut thrown = Thrown::new(self.last_entity_id, uuid, kind, from, stack.with_count(1));
        thrown.launch(spread(aim, POWER, 1.0, &mut self.entities.random));
        for (velocity, moved) in thrown.velocity.iter_mut().zip([moved[0], lift, moved[2]]) {
            *velocity += moved;
        }
        (thrown.owner, thrown.owner_id) = (Some(owner), id);
        self.add_entity(thrown);
    }

    /// `onHit` of those which met something in this tick.
    pub(super) fn break_thrown(&mut self) {
        if self.thrown().is_empty() {
            return;
        }
        let struck: Vec<_> = self
            .entities
            .store
            .live_mut()
            .filter_map(|entry| match &mut entry.entity {
                Entity::Thrown(one) => {
                    let struck = one.struck.take()?;
                    let hit = Hit {
                        id: one.id,
                        kind: one.kind,
                        item: one.stack.kind.item,
                        owner: one.owner,
                        position: one.position,
                        velocity: one.velocity,
                    };
                    Some((hit, struck))
                }
                _ => None,
            })
            .collect();
        let mut broken = Vec::with_capacity(struck.len());
        for (hit, struck) in struck {
            if let Struck::Entity(target) = struck {
                self.hit_by_thrown(&hit, target);
            }
            let event = EntityEvent {
                entity_id: hit.id,
                event: BROKEN,
            };
            self.send_to_viewers(hit.id, &Clientbound::EntityEvent(event));
            broken.push(hit.id);
        }
        self.remove_entities(&broken);
    }

    /// `onHitEntity`: no damage, yet a creature flinches and is pushed. A player does too if
    /// the item is one of those which do (`Player.hurtServer`), as a snowball.
    fn hit_by_thrown(&mut self, hit: &Hit, target: i32) {
        let mut owners = self.players.iter();
        let shooter = owners
            .find(|(_, playing)| Some(playing.uuid) == hit.owner)
            .map(|(&id, _)| id);
        let Some(cause) = DAMAGE_TYPE.registry.id("minecraft:thrown") else {
            return;
        };
        if self.players.contains_key(&target) {
            // Only a `ThrowableBallProjectile` has its item as its weapon, not the egg.
            let tag = "minecraft:knocks_back_players_even_with_zero_damage";
            let name = hit.kind.name().replace("minecraft:", "entity.minecraft.");
            let through = Through {
                id: hit.id,
                position: hit.position,
                velocity: hit.velocity,
                name: Text::translatable(name),
                knocks: hit.kind == EntityType::SNOWBALL && item_tagged(hit.item, tag),
            };
            self.damaged_by(target, cause, 0.0, shooter, Some(through));
        } else {
            let direct = Some((hit.id, hit.velocity));
            self.hurt_mob_by(target, cause, 0.0, shooter, direct);
        }
    }
}

/// What a projectile which met something was.
struct Hit {
    id: i32,
    kind: EntityType,
    item: Item,
    owner: Option<u128>,
    position: [f64; 3],
    velocity: [f64; 3],
}

#[cfg(test)]
mod tests;
