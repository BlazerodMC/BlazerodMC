//! What is not a player and goes through a Nether portal (`Entity.handlePortal`): it crosses at
//! the first tick in it, as it is saved, once the other side is read and loaded.
//!
//! Until then it stays and is saved where it is, so it is never in two worlds. One search and
//! one exit serve all which go to the same place.

use std::collections::HashMap;

use blazerod_data::{EntityType, TicketType};
use blazerod_nbt::Tag;
use blazerod_world::ChunkPos;

use super::level::coordinate_scale;
use super::portal_exit::{NEAR_IN_NETHER, NEAR_IN_OVERWORLD, PortalEntry, Rectangle, Wanted};
use super::portals::{EXIT_RADIUS, NETHER, OVERWORLD, chunk, portal_within};
use super::travel::Travel;
use super::{Game, LEVELS, sitters};
use crate::block_data::without;
use crate::entities::Entity;
use crate::game::entities::ticks;
use crate::item_entity::nbt::rotation;
use crate::loaded_chunks::poi::Found;

/// `Entity.getDimensionChangingDelay`, of most, of projectiles and of vehicles.
const DELAY: i32 = 300;
const PROJECTILE_DELAY: i32 = 2;
const VEHICLE_DELAY: i32 = 10;
/// How long the answer of a search serves those who keep coming.
const KEPT: u32 = 300;

/// The ways out which are awaited from the dimension, by the chunk they lead to.
#[derive(Debug, Default)]
pub(super) struct Ways {
    ways: HashMap<ChunkPos, Way>,
    /// The searches of an exit among the loaded chunks, and of records.
    #[cfg(test)]
    pub(super) counted: [usize; 2],
}

#[derive(Debug)]
struct Way {
    request: u64,
    records: Option<Vec<Found>>,
    age: u32,
    used: bool,
}

/// One who stands in a portal and may go.
struct Goer {
    id: i32,
    at: [i32; 3],
    delay: i32,
}

/// The exits looked for this tick, by target: `None` for those whose chunks are asked.
type Exits = HashMap<[i32; 3], Option<Option<Rectangle>>>;

/// The cooldown of `entity` after a crossing; `None` for what never goes through
/// (`canUsePortal`). Ender pearls stay for now: their owner would have to follow.
fn delay_of(entity: &Entity) -> Option<i32> {
    match entity {
        Entity::Item(_)
        | Entity::Orb(_)
        | Entity::Falling(_)
        | Entity::Tnt(_)
        // A marker has no box, and is in no portal.
        | Entity::ArmorStand(_) => Some(DELAY),
        Entity::Mob(mob) => {
            let boss = matches!(
                mob.species.kind,
                EntityType::WITHER | EntityType::ENDER_DRAGON
            );
            (!boss && mob.vehicle.is_none() && mob.asleep.is_none()).then_some(DELAY)
        }
        Entity::Thrown(thrown) => {
            (thrown.kind != EntityType::ENDER_PEARL).then_some(PROJECTILE_DELAY)
        }
        Entity::Arrow(_) | Entity::Fireball(_) | Entity::WindCharge(_) | Entity::Rocket(_) => {
            Some(PROJECTILE_DELAY)
        }
        Entity::Boat(_) | Entity::Minecart(_) => Some(VEHICLE_DELAY),
        Entity::Bobber(_)
        | Entity::Bolt(_)
        | Entity::Cloud(_)
        | Entity::OminousItem(_)
        | Entity::Frame(_) => None,
    }
}

fn doubles(values: [f64; 3]) -> Tag {
    Tag::List(values.map(Tag::Double).to_vec())
}

impl Game {
    /// A tick of the portals, for the entities of the dimension in the fields.
    pub(super) fn tick_portal_entities(&mut self) {
        let mut exits = Exits::new();
        for goer in self.goers() {
            self.send_through(&goer, &mut exits);
        }
        let mut dropped = Vec::new();
        self.entities.ways.ways.retain(|_, way| {
            way.age += 1;
            let kept = std::mem::take(&mut way.used) && way.age < KEPT;
            if !kept {
                dropped.push(way.request);
            }
            kept
        });
        for request in dropped {
            self.forget_portals(request);
        }
    }

    /// Runs the cooldowns, and says who stands in a portal without one.
    fn goers(&mut self) -> Vec<Goer> {
        let (chunks, tickets) = (&self.chunks, &self.tickets);
        let mut goers = Vec::new();
        for entry in self.entities.store.live_mut() {
            let entity = &mut entry.entity;
            let [x, _, z] = entity.body().position.map(|c| c.floor() as i32);
            if !ticks(chunks, tickets, [x >> 4, z >> 4]) {
                continue;
            }
            let cooling = entity.body().portal_cooldown > 0;
            if cooling {
                entity.body_mut().portal_cooldown -= 1;
            }
            let Some(delay) = delay_of(entity) else {
                continue;
            };
            let Some(at) = portal_within(chunks, entity.body().bounds()) else {
                continue;
            };
            if cooling {
                // It does not run out while it stays.
                entity.body_mut().portal_cooldown = delay;
                continue;
            }
            let id = entity.id();
            goers.push(Goer { id, at, delay });
        }
        goers
    }

    fn cool_down(&mut self, id: i32, delay: i32) {
        if let Some(at) = self.entities.store.index(id) {
            let entry = self.entities.store.entry_mut(at);
            entry.entity.body_mut().portal_cooldown = delay;
        }
    }

    fn send_through(&mut self, goer: &Goer, exits: &mut Exits) {
        let from = self.dimension;
        let to = if from == NETHER { OVERWORLD } else { NETHER };
        let barred = to == NETHER && !self.game_rules.values.allow_entering_nether_using_portals;
        if barred || self.reach_rank(LEVELS[to]).is_none() {
            return self.cool_down(goer.id, goer.delay);
        }
        let Some(at) = self.entities.store.index(goer.id) else {
            return;
        };
        let entity = &self.entities.store.entry(at).entity;
        let body = entity.body();
        let position = body.position;
        let size = [body.half_width() * 2.0, body.height()];
        let living = matches!(entity, Entity::Mob(_) | Entity::ArmorStand(_));
        let Some(entry) = self.portal_entry(goer.at, position, size, living) else {
            return;
        };
        let scale = coordinate_scale(from) / coordinate_scale(to);
        let Some(target) = self.in_level(to, |there| there.portal_target(position, scale)) else {
            return;
        };
        let near = if to == NETHER {
            NEAR_IN_NETHER
        } else {
            NEAR_IN_OVERWORLD
        };
        let key = chunk(target);
        let records = match self.entities.ways.ways.get(&key) {
            Some(way) => way.records.clone(),
            None => {
                // The whole chunk of targets is served.
                let middle = [(key.x << 4) + 8, target[1], (key.z << 4) + 8];
                let asked = self.in_level(to, |there| there.ask_portals(middle, near + 8));
                let Some(request) = asked else {
                    return;
                };
                #[cfg(test)]
                {
                    self.entities.ways.counted[1] += 1;
                }
                let way = Way {
                    request,
                    records: None,
                    age: 0,
                    used: true,
                };
                self.entities.ways.ways.insert(key, way);
                None
            }
        };
        let records = records.or_else(|| {
            let request = self.entities.ways.ways.get(&key)?.request;
            let found = self.portals_found(request)?;
            let way = self.entities.ways.ways.get_mut(&key)?;
            way.records = Some(found.clone());
            Some(found)
        });
        if let Some(way) = self.entities.ways.ways.get_mut(&key) {
            way.used = true;
        }
        self.in_level(to, |there| {
            there
                .tickets
                .add_with_radius(TicketType::PORTAL, chunk(target), 0);
        });
        let Some(records) = records else {
            return;
        };
        #[cfg(test)]
        if !exits.contains_key(&target) {
            self.entities.ways.counted[0] += 1;
        }
        let arrived = self.in_level(to, |there| {
            there.exit_for(target, to == NETHER, &entry, &records, exits)
        });
        let Some(arrival) = arrived.flatten() else {
            return;
        };
        let Some((position, turn)) = arrival else {
            // No portal and no room for one.
            return self.cool_down(goer.id, goer.delay);
        };
        self.cross_over(goer, to, position, turn);
    }

    /// In the destination: `Some` once the exit of `target` is ready, with the place and the
    /// turn of this one, or nothing if there is no way.
    #[allow(clippy::option_option)]
    fn exit_for(
        &mut self,
        target: [i32; 3],
        to_nether: bool,
        entry: &PortalEntry,
        records: &[Found],
        exits: &mut Exits,
    ) -> Option<Option<([f64; 3], f32)>> {
        let found = match exits.get(&target) {
            Some(&found) => found?,
            None => {
                let found = self.exit_portal(target, to_nether, entry, records);
                if let Err(Wanted(chunks)) = &found {
                    for &pos in chunks {
                        self.tickets.add_with_radius(TicketType::PORTAL, pos, 0);
                    }
                }
                let found = found.ok();
                exits.insert(target, found);
                found?
            }
        };
        let Some(rectangle) = found else {
            return Some(None);
        };
        let exit = self.place_in(rectangle, entry);
        let pos = chunk(exit.position.map(|c| c.floor() as i32));
        self.tickets
            .add_with_radius(TicketType::PORTAL, pos, EXIT_RADIUS);
        // Its chunk and the entities of its file come first.
        let ready = self.chunks.get(pos).is_some() && self.entities_are_read(pos);
        ready.then_some(Some((exit.position, exit.turn)))
    }

    /// Takes the entity out of the dimension in the fields and puts it into `to`.
    fn cross_over(&mut self, goer: &Goer, to: usize, position: [f64; 3], turn: f32) {
        let store = &self.entities.store;
        let Some(at) = store.index(goer.id) else {
            return;
        };
        let entity = &store.entry(at).entity;
        let mut ids = vec![goer.id];
        ids.extend(sitters::mob_riders(store, entity));
        let mut data = sitters::save_with_riders(store, entity);
        let [yaw, pitch] = rotation(data.get("Rotation"));
        data.insert("Pos", doubles(position));
        let rotation = vec![Tag::Float(yaw + turn), Tag::Float(pitch)];
        data.insert("Rotation", Tag::List(rotation));
        data.insert("PortalCooldown", Tag::Int(goer.delay));
        // Who sits in it, in the order of their seats.
        let seated = match entity {
            Entity::Boat(boat) => boat.riders.as_slice(),
            Entity::Minecart(cart) => cart.riders.as_slice(),
            _ => &[],
        };
        let riders: Vec<i32> = seated
            .iter()
            .copied()
            .filter(|id| self.players.contains_key(id))
            .collect();
        let (uuid, yaws): (u128, Vec<[f32; 2]>) = (
            entity.uuid(),
            riders
                .iter()
                .filter_map(|id| self.players.get(id))
                .map(|playing| [playing.player.yaw, playing.player.pitch])
                .collect(),
        );
        // `removeAfterChangingDimensions`.
        data = without(&data, &["leash"]);
        if let Some(Tag::List(riders)) = data.get("Passengers").cloned() {
            let moved = riders.into_iter().map(|rider| match rider {
                Tag::Compound(mut rider) => {
                    rider.insert("Pos", doubles(position));
                    Tag::Compound(rider)
                }
                other => other,
            });
            data.insert("Passengers", Tag::List(moved.collect()));
        }
        // Not destroyed: what it holds goes with it.
        self.unload_entities(&ids);
        self.in_level(to, |there| {
            if let Some(unheld) = there.enter(data) {
                there.keep_unheld(position, vec![unheld]);
            }
        });
        // They follow what they sit in, once it is there.
        for (id, [yaw, pitch]) in riders.into_iter().zip(yaws) {
            self.stay(id);
            self.travels.push(Travel {
                id,
                to,
                place: Some((position, [yaw + turn, pitch])),
                portal: Some(turn),
                mount: Some(uuid),
            });
        }
    }
}

#[cfg(test)]
mod tests;
