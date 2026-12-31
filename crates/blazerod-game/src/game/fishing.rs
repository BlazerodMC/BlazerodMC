//! The fishing rod (`FishingRodItem`, `FishingHook`): casting, what the bobber holds on to, and
//! reeling it in. Nothing bites yet.

use blazerod_data::{Item, SoundEvent};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::thrown::NEUTRAL_SOURCE;
use crate::bobber::Bobber;
use crate::collision::Bounds;
use crate::item_entity::ItemEntity;
use crate::mob::Mob;

/// The index of the data which names what a bobber holds, as its id plus one.
const HOOKED: u8 = 8;
/// The entity event which has the player who is held pull themselves.
const PULLED: i8 = 31;
/// The farthest its owner may be.
const LINE: f64 = 32.0;
/// How far around a flying bobber items are looked at.
const ITEMS_NEAR: f64 = 8.0;

/// What players are told a bobber holds.
pub(super) fn data(bobber: &Bobber) -> Vec<(u8, EntityValue<'static>)> {
    let held = bobber.hooked.map_or(0, |id| id + 1);
    vec![(HOOKED, EntityValue::Int(held))]
}

impl Game {
    /// The use of the rod in a hand of the player `id`: cast, or reel in what is out.
    pub(super) fn use_rod(&mut self, id: i32, offhand: bool) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let (uuid, slot) = (playing.uuid, playing.hand_slot(offhand));
        let at = playing.player.position;
        let eyes = [at[0], at[1] + f64::from(playing.size().eye), at[2]];
        let look = [playing.player.yaw, playing.player.pitch];
        let out = self.bobber_of(uuid);
        let (sound, volume) = match out {
            Some(bobber) => {
                let wear = self.reel(bobber, at);
                if wear > 0 {
                    self.damage_item(id, slot, wear);
                }
                (SoundEvent::ENTITY_FISHING_BOBBER_RETRIEVE, 1.0)
            }
            None => (SoundEvent::ENTITY_FISHING_BOBBER_THROW, 0.5),
        };
        let pitch = 0.4 / (self.entities.random.next_float() * 0.4 + 0.8);
        let sound = i32::from(sound.id());
        self.play_sound(None, at, sound, NEUTRAL_SOURCE, volume, pitch);
        if out.is_none() {
            let uuid_of_it = self.random_uuid();
            self.last_entity_id += 1;
            let bobber = Bobber::cast(
                self.last_entity_id,
                uuid_of_it,
                (id, uuid),
                eyes,
                look,
                &mut self.entities.random,
            );
            self.add_entity(bobber);
        }
    }

    fn bobber_of(&self, owner: u128) -> Option<i32> {
        let bobbers = self.entities.store.of::<Bobber>();
        let mut bobbers = bobbers.iter();
        bobbers.find(|one| one.owner == owner).map(|one| one.id)
    }

    /// `FishingHook.retrieve` for an owner who stands at `owner`: what the rod wears by.
    fn reel(&mut self, id: i32, owner: [f64; 3]) -> i32 {
        let Some(bobber) = self.entities.store.get::<Bobber>(id) else {
            return 0;
        };
        let (at, hooked, grounded) = (bobber.position, bobber.hooked, bobber.on_ground);
        let mut wear = 0;
        if let Some(target) = hooked {
            let pull: [f64; 3] = std::array::from_fn(|a| (owner[a] - at[a]) * 0.1);
            let add = |velocity: &mut [f64; 3]| {
                for (v, by) in velocity.iter_mut().zip(pull) {
                    *v += by;
                }
            };
            wear = 5;
            if let Some(item) = self.entities.store.get_mut::<ItemEntity>(target) {
                add(&mut item.velocity);
                item.needs_sync = true;
                wear = 3;
            } else if let Some(mob) = self.entities.store.get_mut::<Mob>(target) {
                add(&mut mob.velocity);
                mob.needs_sync = true;
            }
            // A player moves by their own client, which this event tells to.
            let event = Clientbound::EntityEvent(EntityEvent {
                entity_id: id,
                event: PULLED,
            });
            self.send_to_viewers(id, &event);
        }
        if grounded {
            wear = 2;
        }
        self.remove_entities(&[id]);
        wear
    }

    /// Before the bobbers move: those whose owner fishes no more go, and each follows what it
    /// holds.
    pub(super) fn tend_bobbers(&mut self) {
        let bobbers = self.entities.store.of::<Bobber>();
        if bobbers.is_empty() {
            return;
        }
        let out: Vec<_> = bobbers
            .iter()
            .map(|one| (one.id, one.owner, one.position, one.hooked, one.floating))
            .collect();
        let mut over = Vec::new();
        for (id, owner, at, hooked, floating) in out {
            if !self.still_fishes(owner, at) {
                over.push(id);
                continue;
            }
            let held = hooked.map(|target| self.held_at(target));
            let near = match hooked.is_none() && !floating {
                true => self.items_near(at),
                false => Vec::new(),
            };
            let Some(bobber) = self.entities.store.get_mut::<Bobber>(id) else {
                continue;
            };
            bobber.near = near;
            match held {
                Some(Some(position)) => {
                    bobber.position = position;
                    bobber.needs_sync = true;
                }
                // It is gone: the bobber falls again.
                Some(None) => bobber.hook(None),
                None => {}
            }
        }
        self.remove_entities(&over);
    }

    /// `shouldStopFishing`, turned round: alive, a rod in a hand, and near enough.
    fn still_fishes(&mut self, owner: u128, bobber: [f64; 3]) -> bool {
        let mut players = self.players.values_mut();
        let Some(playing) = players.find(|playing| playing.uuid == owner) else {
            return false;
        };
        let player = &playing.player;
        if player.health <= 0.0 || player.game_mode == GameType::Spectator {
            return false;
        }
        let far: f64 = (0..3)
            .map(|a| (player.position[a] - bobber[a]).powi(2))
            .sum();
        let rod = |stack: Option<crate::inventory::Stack>| {
            stack.is_some_and(|stack| stack.kind.item == Item::FISHING_ROD)
        };
        far <= LINE * LINE && (rod(playing.held(false)) || rod(playing.held(true)))
    }

    /// Where a bobber sits on `target`, four fifths up it, if it is still there.
    fn held_at(&self, target: i32) -> Option<[f64; 3]> {
        let (mut at, height) = if let Some(them) = self.players.get(&target) {
            let there = them.player.health > 0.0 && them.player.game_mode != GameType::Spectator;
            there.then(|| (them.player.position, f64::from(them.size().height)))?
        } else if let Some(mob) = self.mobs().get(target) {
            (!mob.dead()).then(|| (mob.position, mob.height()))?
        } else {
            let item = self.entities.store.get::<ItemEntity>(target)?;
            (item.position, item.height())
        };
        at[1] += height * 0.8;
        Some(at)
    }

    fn items_near(&self, at: [f64; 3]) -> Vec<(i32, Bounds)> {
        let near = |position: [f64; 3]| (0..3).all(|a| (position[a] - at[a]).abs() < ITEMS_NEAR);
        let items = self.entities.store.of::<ItemEntity>();
        let items = items.iter().filter(|item| near(item.position));
        items.map(|item| (item.id, item.bounds())).collect()
    }
}

#[cfg(test)]
mod tests;
