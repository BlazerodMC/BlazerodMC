//! What is not a player and goes through a Nether portal (`Entity.handlePortal`): what has
//! touched one, even in passing, is held still until the other side is read and loaded, then
//! crosses as it is saved.
//!
//! Until then it is here alone, so never in two worlds. One search and one exit serve all which
//! go to the same place.

use std::collections::HashMap;
use std::sync::Arc;

use blazerod_data::{Block, EntityType, TicketType};
use blazerod_nbt::Tag;
use blazerod_world::ChunkPos;

use super::level::coordinate_scale;
use super::portal_exit::{NEAR_IN_NETHER, NEAR_IN_OVERWORLD, PortalEntry, Rectangle, Wanted};
use super::portals::{EXIT_RADIUS, NETHER, OVERWORLD, chunk};
use super::{Game, LEVELS, sitters};
use crate::body::Body;
use crate::collision::BlockView;
use crate::entities::Entity;
use crate::game::entities::ticks;
use crate::item_entity::nbt::{motion, rotation};
use crate::loaded_chunks::LoadedChunks;
use crate::loaded_chunks::poi::Found;

/// `Entity.getDimensionChangingDelay`, of most, of projectiles and of vehicles.
const DELAY: i32 = 300;
const PROJECTILE_DELAY: i32 = 2;
const VEHICLE_DELAY: i32 = 10;
/// A move longer than this is not followed, only where it ends.
const SWEPT: f64 = 16.0;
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
    records: Option<Arc<Vec<Found>>>,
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
        Entity::Item(_) | Entity::Orb(_) | Entity::Falling(_) | Entity::Tnt(_) => Some(DELAY),
        // A marker takes part in no physics.
        Entity::ArmorStand(stand) => (!stand.marker).then_some(DELAY),
        Entity::Mob(mob) => {
            let boss = matches!(
                mob.species.kind,
                EntityType::WITHER | EntityType::ENDER_DRAGON
            );
            let here = mob.vehicle.is_none() && mob.asleep.is_none() && !mob.dead();
            (!boss && here).then_some(DELAY)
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

/// The first cell of portal which `body` has been in on its straight way from `from`.
fn crossed(chunks: &LoadedChunks, from: [f64; 3], body: &Body) -> Option<[i32; 3]> {
    let to = body.position;
    let from = match (0..3).all(|a| (to[a] - from[a]).abs() <= SWEPT) {
        true => from,
        false => to,
    };
    // Where the feet are when the box reaches into a cell, by how much on each side of it.
    let (half, height) = (body.half_width(), body.height());
    let (before, after) = ([half, height, half], [half, 0.0, half]);
    let cells: [_; 3] = std::array::from_fn(|a| {
        let low = from[a].min(to[a]) - after[a] + 1.0e-5;
        let high = from[a].max(to[a]) + before[a] - 1.0e-5;
        low.floor() as i32..=high.floor() as i32
    });
    // When on the way, from 0 to 1, the box enters the cell.
    let entered = |cell: [i32; 3]| {
        let (mut first, mut last) = (0.0_f64, 1.0_f64);
        for a in 0..3 {
            let low = f64::from(cell[a]) - before[a] + 1.0e-5;
            let high = f64::from(cell[a]) + 1.0 + after[a] - 1.0e-5;
            let step = to[a] - from[a];
            if step == 0.0 {
                if from[a] <= low || from[a] >= high {
                    return None;
                }
                continue;
            }
            let [one, other] = [low, high].map(|side| (side - from[a]) / step);
            first = first.max(one.min(other));
            last = last.min(one.max(other));
        }
        (first <= last).then_some(first)
    };
    let mut met: Option<(f64, [i32; 3])> = None;
    for x in cells[0].clone() {
        for y in cells[1].clone() {
            for z in cells[2].clone() {
                let state = chunks.block_state(x, y, z);
                if state.is_some_and(|state| state.block() == Block::NETHER_PORTAL)
                    && let Some(when) = entered([x, y, z])
                    && met.is_none_or(|(first, _)| when < first)
                {
                    met = Some((when, [x, y, z]));
                }
            }
        }
    }
    met.map(|(_, cell)| cell)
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

    /// Runs the cooldowns, and says who has touched a portal without one.
    fn goers(&mut self) -> Vec<Goer> {
        let (chunks, tickets) = (&self.chunks, &self.tickets);
        let mut goers = Vec::new();
        for entry in self.entities.store.live_mut() {
            let entity = &mut entry.entity;
            let position = entity.body().position;
            let [x, _, z] = position.map(|c| c.floor() as i32);
            if !ticks(chunks, tickets, [x >> 4, z >> 4]) {
                continue;
            }
            let cooling = entity.body().portal_cooldown > 0;
            if cooling {
                entity.body_mut().portal_cooldown -= 1;
            }
            let from = entity.body_mut().portal_from.replace(position);
            let Some(delay) = delay_of(entity) else {
                entity.body_mut().held = None;
                continue;
            };
            let id = entity.id();
            if let Some(at) = entity.body().held {
                goers.push(Goer { id, at, delay });
                continue;
            }
            let from = from.unwrap_or(position);
            let Some(at) = crossed(chunks, from, entity.body()) else {
                continue;
            };
            if cooling {
                // It does not run out while it stays.
                entity.body_mut().portal_cooldown = delay;
                continue;
            }
            entity.body_mut().held = Some(at);
            goers.push(Goer { id, at, delay });
        }
        goers
    }

    /// No way for this one: it goes on where it is, and waits before it tries again.
    fn go_on_here(&mut self, id: i32, delay: i32) {
        if let Some(at) = self.entities.store.index(id) {
            let body = self.entities.store.entry_mut(at).entity.body_mut();
            (body.portal_cooldown, body.held) = (delay, None);
        }
    }

    fn send_through(&mut self, goer: &Goer, exits: &mut Exits) {
        let from = self.dimension;
        let to = if from == NETHER { OVERWORLD } else { NETHER };
        let barred = to == NETHER && !self.game_rules.values.allow_entering_nether_using_portals;
        if barred || self.reach_rank(LEVELS[to]).is_none() {
            return self.go_on_here(goer.id, goer.delay);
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
            let found = Arc::new(self.portals_found(request)?);
            let way = self.entities.ways.ways.get_mut(&key)?;
            way.records = Some(Arc::clone(&found));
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
            return self.go_on_here(goer.id, goer.delay);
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
        // `createDimensionTransition`: the motion turns with it (`ROTATE_DELTA`). A leash stays
        // in the entry, as in vanilla's copy of it.
        if turn != 0.0 {
            let [x, y, z] = motion(data.get("Motion"));
            data.insert("Motion", doubles([-z, y, x]));
        }
        // The players who sit in it, in the order of their seats.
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
        let uuid = entity.uuid();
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
        // They leave with it and sit in it again at once, as one step (`teleportCrossDimension`):
        // it never ticks with their seats free.
        let mut leaving = Vec::new();
        for id in riders {
            self.stay(id);
            let Some(playing) = self.players.get(&id) else {
                continue;
            };
            let look = [playing.player.yaw + turn, playing.player.pitch];
            leaving.extend(self.depart(id).map(|playing| (id, playing, look)));
        }
        // Not destroyed: what it holds goes with it.
        self.unload_entities(&ids);
        self.in_level(to, |there| {
            if let Some(unheld) = there.enter(data) {
                there.keep_unheld(position, vec![unheld]);
            }
            for (id, playing, look) in leaving {
                there.arrive(id, playing, Some((position, look)), Some(turn));
                there.sit_again(id, uuid);
            }
        });
    }
}

#[cfg(test)]
mod tests;
