//! The entities that are not players, of all kinds: what players see of them and their part of
//! the level tick. What differs from one kind to another is in the module of each.
//!
//! What vanilla lets one observe (`ServerLevel.tick`, `ChunkMap.TrackedEntity`, `ServerEntity`):
//! an entity is paired with the players in range as it is created; visibility is re-examined when
//! it changes section and when a player moves; its changes go out after all entities have ticked.

use super::armor_stands;
use super::frames;
use super::wither;
use crate::armor_stand::ArmorStand;
use crate::block::Direction;
use crate::hanging::Frame;
use blazerod_data::Block;
use std::collections::BTreeMap;
use std::hash::{BuildHasher, RandomState};

use blazerod_data::EntityType;
use blazerod_nbt::Compound;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{BundleDelimiter, EntityValue, SetEntityData};
use blazerod_world::ChunkPos;
use blazerod_world::save::Difficulty;
use blazerod_worldgen::random::LegacyRandom;

use super::boats;
use super::carts;
use super::fishing;
use super::movement::View;
use super::riding;
use super::visibility::{removal, within_reach};
use super::{
    Game, Out, Playing, arrows, chunk_of, cloud, encoded, end_crystals, entity_files, fireballs,
    items, mobs, orbs, portal_entities, rockets, thrown,
};
use super::{falling, tnt};
use crate::block_data::without;
use crate::chunk_levels::ENTITY_TICKING_LEVEL;
use crate::chunk_tickets::ChunkTickets;
use crate::entities::flying::{Flying, by_flight};
use crate::entities::{Entity, Store, section};
use crate::experience_orb::Surroundings;
use crate::loaded_chunks::LoadedChunks;
use crate::mirror::{Mirror, State, Update};

/// The entities that are not players. Vanilla seeds `Level.random` from no fixed value.
#[derive(Debug)]
pub(super) struct Entities {
    pub(super) store: Store,
    pub(super) files: entity_files::Files,
    /// Those who wait for the other side of a portal.
    pub(super) ways: portal_entities::Ways,
    pub(super) random: LegacyRandom,
    /// How many entities the plates have weighed.
    #[cfg(test)]
    pub(super) weighed: usize,
}

impl Default for Entities {
    fn default() -> Self {
        let seed = RandomState::new().hash_one(0);
        Self {
            store: Store::default(),
            files: entity_files::Files::default(),
            ways: portal_entities::Ways::default(),
            random: LegacyRandom::new(seed as i64),
            #[cfg(test)]
            weighed: 0,
        }
    }
}

#[cfg(test)]
impl Entities {
    pub(super) fn tracked(&self, id: i32) -> &Tracked {
        let at = self.store.index(id).expect("the entity is there");
        &self.store.entry(at).tracked
    }
}

/// What players know of an entity.
#[derive(Debug)]
pub(crate) struct Tracked {
    id: i32,
    uuid: u128,
    kind: EntityType,
    /// How far it is seen, in blocks, before `entity-broadcast-range-percentage`.
    range: i32,
    pub(super) mirror: Mirror,
    /// The section when visibility was last examined.
    section: [i32; 3],
    /// It has changed section since its last announcement.
    changed_section: bool,
    /// The data has yet to be announced, for what does not mark its own changes.
    unsent: bool,
    /// The data as last sent, for newcomers.
    pub(super) data: Vec<(u8, EntityValue<'static>)>,
    /// Sorted.
    pub(super) viewers: Vec<i32>,
    /// The spawn packets, until the next announcement.
    appearance: Option<Vec<Out>>,
    /// The removal packet, encoded once for all those who lose sight of it.
    departure: Option<Out>,
}

/// The yaw and the pitch of a frame (`ItemFrame.setDirection`).
fn frame_angles(frame: &Frame) -> (f32, f32) {
    match frame.facing {
        Direction::Down => (0.0, 90.0),
        Direction::Up => (0.0, -90.0),
        Direction::South => (0.0, 0.0),
        Direction::West => (90.0, 0.0),
        Direction::North => (180.0, 0.0),
        Direction::East => (270.0, 0.0),
    }
}

fn state(entity: &Entity) -> State {
    let body = entity.body();
    // None of these turns its head.
    let (yaw, pitch, head_yaw, pushed) = by_flight!(
        entity,
        one => {
            let ([pitch, yaw], pushed) = one.angles();
            (yaw, pitch, 0.0, pushed)
        },
        {
            Entity::Item(item) => (item.yaw, item.pitch, 0.0, item.needs_sync),
            Entity::Orb(orb) => (orb.yaw, 0.0, 0.0, orb.needs_sync),
            Entity::Mob(mob) => (mob.yaw, mob.pitch, mob.head_yaw, mob.needs_sync),
            Entity::Cloud(cloud) => (0.0, 0.0, 0.0, cloud.needs_sync),
            Entity::Falling(block) => (0.0, 0.0, 0.0, block.needs_sync),
            Entity::Tnt(tnt) => (0.0, 0.0, 0.0, tnt.needs_sync),
            Entity::Boat(boat) => (boat.yaw, 0.0, 0.0, boat.needs_sync),
            Entity::Minecart(cart) => (cart.yaw, 0.0, 0.0, cart.needs_sync),
            Entity::ArmorStand(stand) => (stand.yaw, 0.0, stand.yaw, stand.needs_sync),
            Entity::Bolt(_) | Entity::OminousItem(_) => (0.0, 0.0, 0.0, false),
            Entity::EndCrystal(one) => (one.yaw, one.pitch, 0.0, one.needs_sync),
            Entity::Frame(frame) => {
                let (yaw, pitch) = frame_angles(frame);
                (yaw, pitch, 0.0, false)
            },
        }
    );
    State {
        // A hanging thing is announced by its cell (`HangingEntity.getAddEntityPacket`).
        position: match entity {
            Entity::Frame(frame) => frame.block.map(f64::from),
            _ => body.position,
        },
        yaw,
        pitch,
        head_yaw,
        on_ground: body.on_ground,
        velocity: body.velocity,
        pushed,
        sync_position: body.sync_position,
        collided: [body.horizontal_collision, body.vertical_collision],
        // `PrimedTnt.tick`, `FallingBlockEntity.tick`: whatever they touch.
        exact: matches!(entity, Entity::Falling(_) | Entity::Tnt(_))
            && (body.horizontal_collision || body.vertical_collision),
    }
}

impl Tracked {
    pub(crate) fn of(entity: &Entity) -> Self {
        let now = state(entity);
        let id = entity.id();
        let kind = by_flight!(entity, one => one.flown_type(), {
            Entity::Item(_) => EntityType::ITEM,
            Entity::Orb(_) => EntityType::EXPERIENCE_ORB,
            Entity::Mob(mob) => mob.species.kind,
            Entity::Cloud(_) => EntityType::AREA_EFFECT_CLOUD,
            Entity::Falling(_) => EntityType::FALLING_BLOCK,
            Entity::Tnt(_) => EntityType::TNT,
            Entity::Boat(boat) => boat.kind,
            Entity::Minecart(_) => EntityType::MINECART,
            Entity::ArmorStand(_) => ArmorStand::kind(),
            Entity::Bolt(_) => EntityType::LIGHTNING_BOLT,
            Entity::OminousItem(_) => EntityType::OMINOUS_ITEM_SPAWNER,
            Entity::Frame(frame) => frame.kind(),
            Entity::EndCrystal(_) => EntityType::END_CRYSTAL,
        });
        let interval = kind.update_interval();
        let (mirror, data) = match entity {
            Entity::Item(item) => (Mirror::item(id, interval, &now), items::data(item)),
            Entity::Orb(orb) => (Mirror::orb(id, interval, &now), orbs::data(orb)),
            Entity::Mob(mob) => (Mirror::living(id, interval, &now), mobs::data(mob)),
            Entity::Arrow(arrow) => (
                Mirror::arrow(id, interval, &now, arrow.owner_id),
                arrows::data(arrow),
            ),
            Entity::Thrown(thrown) => (
                Mirror::thrown(id, interval, &now, thrown.owner_id),
                thrown::data(thrown),
            ),
            Entity::Fireball(ball) => (
                Mirror::thrown(id, interval, &now, ball.owner_id),
                fireballs::data_of(ball),
            ),
            Entity::Cloud(cloud) => (Mirror::new(id, interval, &now), cloud::data(cloud)),
            Entity::Falling(block) => (
                Mirror::falling(id, interval, &now, i32::from(block.state.id())),
                falling::data(block),
            ),
            Entity::Bolt(_) => (Mirror::new(id, interval, &now), Vec::new()),
            Entity::OminousItem(spawner) => (
                Mirror::new(id, interval, &now),
                items::held(spawner.item.as_ref()),
            ),
            Entity::Rocket(rocket) => (
                Mirror::thrown(id, interval, &now, rocket.owner_id),
                rockets::data(rocket),
            ),
            Entity::Bobber(bobber) => (
                Mirror::thrown(id, interval, &now, bobber.owner_id),
                Vec::new(),
            ),
            Entity::WindCharge(charge) => (
                Mirror::thrown(id, interval, &now, charge.owner_id),
                Vec::new(),
            ),
            Entity::Tnt(entity) => (Mirror::orb(id, interval, &now), tnt::data(entity)),
            Entity::Boat(boat) => (Mirror::new(id, interval, &now), boats::data(boat)),
            Entity::Minecart(cart) => (Mirror::new(id, interval, &now), carts::data(cart)),
            Entity::ArmorStand(stand) => (
                Mirror::living(id, interval, &now),
                armor_stands::data(stand),
            ),
            Entity::EndCrystal(crystal) => {
                (Mirror::new(id, interval, &now), end_crystals::data(crystal))
            }
            Entity::Frame(frame) => (
                Mirror::falling(id, interval, &now, frame.facing as i32),
                frames::data(frame),
            ),
        };
        Self {
            id,
            uuid: entity.uuid(),
            kind,
            range: i32::from(kind.client_tracking_range()) * 16,
            mirror,
            section: section(now.position),
            changed_section: false,
            // The value set on a new orb, thrown item, trident or fallen block marks it: the
            // first announcement sends it again.
            unsent: matches!(entity, Entity::Orb(orb) if orb.value != 0)
                || matches!(entity, Entity::Thrown(_) | Entity::Rocket(_))
                || matches!(entity, Entity::Arrow(arrow) if arrow.kind == EntityType::TRIDENT)
                || matches!(entity, Entity::Falling(block) if block.start != [0; 3]),
            data,
            viewers: Vec::new(),
            appearance: None,
            departure: None,
        }
    }

    /// `getScaledTrackingDistance` of its range, in blocks.
    pub(super) fn range(&self, percentage: i32) -> i32 {
        percentage.saturating_mul(self.range) / 100
    }

    /// Whether the entity, now at `position`, has changed section since last asked.
    fn moved_to(&mut self, position: [f64; 3]) -> bool {
        let now = section(position);
        let moved = std::mem::replace(&mut self.section, now) != now;
        self.changed_section |= moved;
        moved
    }

    pub(super) fn set_data(&self) -> Clientbound<'static> {
        Clientbound::SetEntityData(SetEntityData {
            entity_id: self.id,
            values: self.data.clone(),
        })
    }

    /// `ServerEntity.sendPairingData`, in its bundle.
    fn appearance(&mut self, entity: &Entity) -> &[Out] {
        if self.appearance.is_none() {
            let bundle = || Clientbound::BundleDelimiter(BundleDelimiter {});
            let add = self.mirror.add(self.kind, self.uuid);
            let data = (!self.data.is_empty()).then(|| self.set_data());
            let more = match entity {
                Entity::Mob(mob) => {
                    let mut after = mobs::after_data(mob);
                    // `sendPairingData`: who sits on it, then what it sits on.
                    if !mob.riders.is_empty() {
                        after.push(riding::passengers(mob.id, &mob.riders));
                    }
                    if let Some(vehicle) = mob.vehicle {
                        after.push(riding::passengers(vehicle, &mob.mates));
                    }
                    after
                }
                Entity::ArmorStand(stand) => armor_stands::after_data(stand),
                Entity::Boat(boat) if !boat.riders.is_empty() => {
                    vec![riding::passengers(boat.id, &boat.riders)]
                }
                Entity::Minecart(cart) if !cart.riders.is_empty() => {
                    vec![riding::passengers(cart.id, &cart.riders)]
                }
                _ => Vec::new(),
            };
            let packets = [Some(bundle()), Some(add), data].into_iter().flatten();
            let packets = packets.chain(more).chain([bundle()]);
            self.appearance = Some(packets.filter_map(|p| encoded(&p).ok()).collect());
        }
        self.appearance.as_deref().unwrap_or_default()
    }

    /// `ServerEntity.sendChanges`: appends what this tick must send of `entity`.
    pub(super) fn announce(&mut self, entity: &mut Entity, out: &mut Vec<Update>) {
        let changed = match entity {
            Entity::Item(item) => item.dirty.then(|| items::data(item)),
            // What an orb, a thrown item or a falling block looks like never changes.
            Entity::Orb(_)
            | Entity::Thrown(_)
            | Entity::Falling(_)
            | Entity::Bolt(_)
            | Entity::OminousItem(_)
            | Entity::WindCharge(_)
            | Entity::Fireball(_)
            | Entity::Rocket(_) => self.unsent.then(|| self.data.clone()),
            // Compared with what was last told, so that no change of a creature is forgotten.
            Entity::Mob(mob) => Some(mobs::changes(mob, &self.data)).filter(|now| !now.is_empty()),
            // What a new trident was made with is marked too, and sent again.
            Entity::Arrow(arrow) if self.unsent => Some(arrows::data(arrow)),
            Entity::Arrow(arrow) => arrow.dirty.then(|| arrows::changes(arrow, &self.data)),
            Entity::Cloud(cloud) => cloud.dirty.then(|| cloud::changes(cloud, &self.data)),
            Entity::Tnt(entity) => entity.dirty.then(|| tnt::data(entity)),
            Entity::Boat(boat) => boat.dirty.then(|| boats::data(boat)),
            Entity::Minecart(cart) => cart.dirty.then(|| carts::data(cart)),
            Entity::Bobber(bobber) => bobber.dirty.then(|| fishing::data(bobber)),
            Entity::Frame(frame) => frame.dirty.then(|| frames::data(frame)),
            // Its shape and pose are set when it is made; fire comes and goes.
            Entity::ArmorStand(stand) => stand.dirty.then(|| armor_stands::data(stand)),
            Entity::EndCrystal(crystal) => crystal.dirty.then(|| end_crystals::data(crystal)),
        };
        // What it wears changed: those who see it are told, and a newcomer gets it as it is.
        if let Entity::ArmorStand(stand) = entity
            && let Some(packet) = armor_stands::changes(stand)
        {
            out.push(Update {
                to_self: false,
                packet,
            });
            self.appearance = None;
        }
        if let Entity::Mob(mob) = entity
            && std::mem::take(&mut mob.reseated)
        {
            self.appearance = None;
        }
        // Who sits in it is told at once.
        let seated = match entity {
            Entity::Mob(mob) => std::mem::take(&mut mob.riders_changed)
                .then(|| riding::passengers(mob.id, &mob.riders)),
            Entity::Boat(boat) => std::mem::take(&mut boat.riders_changed)
                .then(|| riding::passengers(boat.id, &boat.riders)),
            Entity::Minecart(cart) => std::mem::take(&mut cart.riders_changed)
                .then(|| riding::passengers(cart.id, &cart.riders)),
            _ => None,
        };
        if let Some(packet) = seated {
            out.push(Update {
                to_self: false,
                packet,
            });
            self.appearance = None;
        }
        let now = state(entity);
        let announced = self.mirror.movement(&now, changed.is_some(), out);
        entity.body_mut().sync_position = false;
        if !announced {
            return;
        }
        if let Some(data) = changed {
            let told = |entity_id, values: Vec<_>| {
                (!values.is_empty()).then_some(Clientbound::SetEntityData(SetEntityData {
                    entity_id,
                    values,
                }))
            };
            let packet = match entity {
                // Those who see it are told what changed, newcomers all that is not defined.
                Entity::Mob(mob) => {
                    self.data = mobs::data(mob);
                    told(self.id, data)
                }
                Entity::Arrow(arrow) => {
                    self.data = arrows::data(arrow);
                    told(self.id, data)
                }
                Entity::Cloud(cloud) => {
                    self.data = cloud::data(cloud);
                    told(self.id, data)
                }
                _ => {
                    self.data = data;
                    Some(self.set_data())
                }
            };
            out.extend(packet.map(|packet| Update {
                to_self: false,
                packet,
            }));
        }
        self.mirror.head(&now, out);
        self.appearance = None;
        self.unsent = false;
        by_flight!(entity, one => one.told(), {
            Entity::Item(item) => (item.needs_sync, item.dirty) = (false, false),
            Entity::Orb(orb) => orb.needs_sync = false,
            Entity::Mob(mob) => mob.needs_sync = false,
            Entity::Cloud(cloud) => (cloud.needs_sync, cloud.dirty) = (false, false),
            Entity::Falling(block) => block.needs_sync = false,
            Entity::Tnt(tnt) => (tnt.needs_sync, tnt.dirty) = (false, false),
            Entity::Boat(boat) => (boat.needs_sync, boat.dirty) = (false, false),
            Entity::Minecart(cart) => (cart.needs_sync, cart.dirty) = (false, false),
            Entity::ArmorStand(stand) => (stand.needs_sync, stand.dirty) = (false, false),
            Entity::Bolt(_) | Entity::OminousItem(_) => {},
            Entity::Frame(frame) => frame.dirty = false,
            Entity::EndCrystal(one) => (one.needs_sync, one.dirty) = (false, false),
        })
    }

    /// Sends `viewer` the appearance or disappearance of the entity if what they see changes.
    fn show(&mut self, entity: &Entity, id: i32, viewer: &mut Playing, visible: bool) {
        match (self.viewers.binary_search(&id), visible) {
            (Err(at), true) => {
                self.viewers.insert(at, id);
                viewer.out.extend_from_slice(self.appearance(entity));
                // `startSeenByPlayer` of a boss.
                if let Entity::Mob(mob) = entity
                    && mob.is_wither()
                {
                    viewer.out.extend(wither::bar_of(mob));
                }
            }
            (Ok(at), false) => {
                self.viewers.remove(at);
                if self.departure.is_none() {
                    self.departure = removal(self.id);
                }
                viewer.out.extend(self.bar_gone());
                viewer.out.extend(self.departure.clone());
            }
            _ => {}
        }
    }

    /// `stopSeenByPlayer`: what takes its bar away, for a wither.
    fn bar_gone(&self) -> Option<Out> {
        (self.kind == EntityType::WITHER)
            .then(|| wither::bar_gone(self.uuid))
            .flatten()
    }

    /// Whether the player `id` saw it.
    fn forget_viewer(&mut self, id: i32) -> bool {
        let seen = self.viewers.binary_search(&id);
        if let Ok(at) = seen {
            self.viewers.remove(at);
        }
        seen.is_ok()
    }

    /// Tells those who see the entity that it is gone, once.
    fn leave(&mut self, players: &mut BTreeMap<i32, Playing>) {
        if self.viewers.is_empty() {
            return;
        }
        let Some(removal) = removal(self.id) else {
            return;
        };
        let bar = self.bar_gone();
        for viewer in std::mem::take(&mut self.viewers) {
            if let Some(viewer) = players.get_mut(&viewer) {
                viewer.out.extend(bar.clone());
                viewer.out.push(removal.clone());
            }
        }
    }

    fn send(&self, players: &mut BTreeMap<i32, Playing>, updates: &mut Vec<Update>) {
        if self.viewers.is_empty() {
            updates.clear();
            return;
        }
        for out in updates.drain(..).filter_map(|u| encoded(&u.packet).ok()) {
            for viewer in &self.viewers {
                if let Some(viewer) = players.get_mut(viewer) {
                    viewer.out.push(out.clone());
                }
            }
        }
    }
}

/// Who sits in a vehicle stays through a change of its data, and what sits stays seated.
fn keep_riders(old: &Entity, new: &mut Entity) {
    match (old, new) {
        (Entity::Boat(old), Entity::Boat(new)) => {
            (new.riders, new.stowed) = (old.riders.clone(), old.stowed.clone());
        }
        (Entity::Minecart(old), Entity::Minecart(new)) => {
            (new.riders, new.stowed) = (old.riders.clone(), old.stowed.clone());
        }
        (Entity::Mob(old), Entity::Mob(new)) => {
            (new.vehicle, new.mates) = (old.vehicle, old.mates.clone());
            new.riders.clone_from(&old.riders);
        }
        _ => {}
    }
}

/// What of `old` is known only while the server runs and has to stay with `new`.
fn keep_links(old: &Entity, new: &mut Entity) {
    match (old, new) {
        // Who sits in a boat stays in it.
        (Entity::Boat(old), Entity::Boat(new)) => new.riders.clone_from(&old.riders),
        // The bar its viewers have.
        (Entity::Mob(old), Entity::Mob(new)) if new.is_wither() => {
            (new.wither.bar, new.wither.named) = (old.wither.bar, old.wither.named.clone());
        }
        // Who shot it, while the data names the same.
        (Entity::Arrow(old), Entity::Arrow(new)) if new.owner == old.owner => {
            new.owner_id = old.owner_id;
        }
        (Entity::Thrown(old), Entity::Thrown(new)) if new.owner == old.owner => {
            new.owner_id = old.owner_id;
        }
        (Entity::Fireball(old), Entity::Fireball(new)) if new.owner == old.owner => {
            new.owner_id = old.owner_id;
        }
        (Entity::Rocket(old), Entity::Rocket(new)) if new.owner == old.owner => {
            new.owner_id = old.owner_id;
        }
        _ => {}
    }
}

/// Pairs the entity at `position` with the players who now see it, and unpairs the others.
fn show_to_all(
    players: &mut BTreeMap<i32, Playing>,
    (percentage, view): (i32, i32),
    (entity, tracked): (&Entity, &mut Tracked),
) {
    let position = entity.body().position;
    let chunk = chunk_of(position);
    let range = tracked.range(percentage);
    for (&id, viewer) in players {
        let visible =
            within_reach(viewer, position, range, view) && viewer.chunks.is_tracked(chunk);
        tracked.show(entity, id, viewer, visible);
    }
}

/// Whether the entities of the chunk at `[x, z]` are in the ticking list: it is entity ticking
/// by its loading level, which reaches the view distance (`PersistentEntitySectionManager`).
pub(super) fn listed(chunks: &LoadedChunks, tickets: &ChunkTickets, [x, z]: [i32; 2]) -> bool {
    let at = ChunkPos { x, z };
    tickets.levels(at).loading <= ENTITY_TICKING_LEVEL && chunks.get(at).is_some()
}

/// Whether the entities of the chunk `x`, `z` tick.
pub(super) fn ticks(chunks: &LoadedChunks, tickets: &ChunkTickets, [x, z]: [i32; 2]) -> bool {
    let at = ChunkPos { x, z };
    tickets.levels(at).simulation <= ENTITY_TICKING_LEVEL && chunks.get(at).is_some()
}

impl Game {
    /// `entity-broadcast-range-percentage` and the view distance, which bound what players see.
    fn entity_reach(&self) -> (i32, i32) {
        let percentage = self.rules.entity_broadcast_range_percentage;
        (percentage, self.rules.view_distance)
    }

    /// Puts `entity`, the newest one, into the world.
    pub(super) fn add_entity(&mut self, entity: impl Into<Entity>) {
        let mut entity = entity.into();
        let jockey = match &mut entity {
            Entity::Mob(mob) => mob.jockey.take(),
            _ => None,
        };
        // Setting the stack marks it: the first announcement sends it again.
        if let Entity::Item(item) = &mut entity {
            item.dirty = true;
        }
        // What it flies over in its first tick counts for a portal.
        let from = entity.body().position;
        entity.body_mut().portal_from = Some(from);
        let reach = self.entity_reach();
        let (chunks, tickets) = (&self.chunks, &self.tickets);
        let store = &mut self.entities.store;
        let at = store.add(entity, |chunk| listed(chunks, tickets, chunk));
        let entry = self.entities.store.entry_mut(at);
        show_to_all(
            &mut self.players,
            reach,
            (&entry.entity, &mut entry.tracked),
        );
        let id = entry.entity.id();
        self.frame_shows(id, false);
        if let Some(rider) = jockey {
            let seated = rider.id;
            self.add_entity(*rider);
            self.sit(seated, id);
        }
    }

    /// `data` in place of what the entity `id` holds (`EntityDataAccessor.setData`): its kind
    /// and its UUID stay. False, changing nothing, for one which this server cannot read so.
    /// Those who see it see it anew.
    pub(super) fn reload_entity(&mut self, id: i32, data: &Compound) -> bool {
        let Some(old) = self.stored(id) else {
            return false;
        };
        let saved = old.save();
        let mut full = without(data, &["id", "UUID"]);
        for key in ["id", "UUID"] {
            if let Some(value) = saved.get(key) {
                full.insert(key, value.clone());
            }
        }
        let Some(mut entity) = Entity::load(id, &full, old.uuid()) else {
            return false;
        };
        keep_links(old, &mut entity);
        keep_riders(old, &mut entity);
        // What a frame tells the comparators is kept beside it.
        let framed = self.entities.store.get::<Frame>(id);
        let framed = framed.map(|frame| (frame.block, frame.map()));
        if framed.is_some() {
            self.frame_shows(id, true);
        }
        let reach = self.entity_reach();
        let (chunks, tickets) = (&self.chunks, &self.tickets);
        let players = &mut self.players;
        let listed = |chunk| listed(chunks, tickets, chunk);
        let store = &mut self.entities.store;
        store.replace(entity, &listed, |tracked| tracked.leave(players));
        if let Some(at) = store.index(id) {
            let entry = store.entry_mut(at);
            show_to_all(players, reach, (&entry.entity, &mut entry.tracked));
        }
        self.after_reload(id, framed);
        true
    }

    /// What stands beside the data of the entity `id`, which has just been read anew: `framed`
    /// is where it hung and with which map, if it is a frame.
    fn after_reload(&mut self, id: i32, framed: Option<([i32; 3], Option<i32>)>) {
        if let Some((cell, map)) = framed {
            let now = self.entities.store.get::<Frame>(id);
            let now = now.map(|frame| (frame.block, frame.map()));
            if let Some(map) = map
                && now != Some((cell, Some(map)))
            {
                self.unframe_map(map, cell);
            }
            self.frame_shows(id, false);
            self.chunks.output_changed(cell, Block::AIR);
            if let Some((now, _)) = now {
                self.chunks.output_changed(now, Block::AIR);
            }
        }
        // A creature which sits somewhere is put back in its seat on the clients.
        let boats = self.boats();
        let boats = boats.iter().map(|boat| (boat.id, &boat.riders));
        let carts = self.minecarts();
        let carts = carts.iter().map(|cart| (cart.id, &cart.riders));
        let seats = boats
            .chain(carts)
            .filter(|(_, riders)| riders.contains(&id));
        let seats: Vec<(i32, Clientbound<'static>)> = seats
            .map(|(vehicle, riders)| (vehicle, riding::passengers(vehicle, riders)))
            .collect();
        for (vehicle, packet) in seats {
            self.send_to_viewers(vehicle, &packet);
        }
        // Who trades with it is offered what it offers now, and who looks into its chest is
        // shown what is in it.
        let customers: Vec<i32> = self
            .players
            .iter()
            .filter(|(_, playing)| playing.trading() == Some(id))
            .map(|(&player, _)| player)
            .collect();
        for player in customers {
            self.show_new_offers(player, id);
        }
        self.show_cargo_viewers(id, None);
    }

    /// Sends `packet` to those who see the entity `id`.
    pub(super) fn send_to_viewers(&mut self, id: i32, packet: &Clientbound<'_>) {
        let Some(at) = self.entities.store.index(id) else {
            return;
        };
        let Ok(out) = encoded(packet) else {
            return;
        };
        for viewer in &self.entities.store.entry_mut(at).tracked.viewers {
            if let Some(viewer) = self.players.get_mut(viewer) {
                viewer.out.push(out.clone());
            }
        }
    }

    /// The body of the entity `id` was set elsewhere: it is then in the section there.
    pub(super) fn entity_moved(&mut self, id: i32) {
        let (chunks, tickets) = (&self.chunks, &self.tickets);
        let store = &mut self.entities.store;
        if let Some(at) = store.index(id) {
            // Put there, not moved: nothing lies on its way.
            store.entry_mut(at).entity.body_mut().portal_from = None;
            store.reindex(at, &|chunk| listed(chunks, tickets, chunk));
        }
    }

    /// Takes out whatever is marked as removed and still listed, whoever marked it and
    /// whenever (`Entity.discard`): at the end of the tick, and before a file is written.
    pub(super) fn remove_marked(&mut self) {
        let marked = self.entities.store.marked();
        if !marked.is_empty() {
            self.remove_entities(&marked);
        }
    }

    /// Destroys the entities `ids`: they leave the world and lose their scores.
    pub(super) fn remove_entities(&mut self, ids: &[i32]) {
        for &id in ids {
            self.leave_seats(id);
        }
        for &id in ids {
            self.spill_cargo(id);
        }
        self.forget_scores(ids);
        // A frame destroyed takes the mark of its map with it, one unloaded does not.
        for &id in ids {
            if let Some(frame) = self.entities.store.get::<Frame>(id)
                && let Some(map) = frame.map()
            {
                let cell = frame.block;
                self.unframe_map(map, cell);
            }
        }
        self.unload_entities(ids);
    }

    /// Takes `ids` out of the world, telling in that order those who saw them.
    pub(super) fn unload_entities(&mut self, ids: &[i32]) {
        for &id in ids {
            self.frame_shows(id, true);
        }
        let players = &mut self.players;
        let store = &mut self.entities.store;
        store.remove(ids, |tracked| tracked.leave(players));
    }

    /// The player `id` moved: which entities they see (`ChunkMap.move`).
    pub(super) fn reconsider_entities(&mut self, id: i32) {
        let (percentage, view) = self.entity_reach();
        let Some(viewer) = self.players.get_mut(&id) else {
            return;
        };
        for entry in self.entities.store.live_mut() {
            let position = entry.entity.body().position;
            let range = entry.tracked.range(percentage);
            // The distance first: it rules out most entities at the least cost.
            let visible = within_reach(viewer, position, range, view)
                && viewer.chunks.is_tracked(chunk_of(position));
            entry.tracked.show(&entry.entity, id, viewer, visible);
        }
    }

    /// The player `id` has left: their client forgets everything by itself.
    /// What is left is for the boss bars, which a client keeps through a change of dimension.
    pub(super) fn forget_viewer(&mut self, id: i32) -> Vec<Out> {
        let live = self.entities.store.live_mut();
        live.filter_map(|entry| {
            let seen = entry.tracked.forget_viewer(id);
            seen.then(|| entry.tracked.bar_gone()).flatten()
        })
        .collect()
    }

    /// A player has taken from the entity `id`: returns who sees it, forgetting them if it is
    /// gone. Vanilla does not tell the new count of what is left, to newcomers either.
    pub(super) fn taken_from(&mut self, id: i32) -> Option<Vec<i32>> {
        let store = &mut self.entities.store;
        let at = store.index(id)?;
        let entry = store.entry_mut(at);
        Some(if entry.entity.removed() {
            std::mem::take(&mut entry.tracked.viewers)
        } else {
            entry.tracked.viewers.clone()
        })
    }

    /// The chunks whose entities start or stop to tick, as the distance manager updates them.
    pub(super) fn follow_ticking_chunks(&mut self) {
        let (chunks, tickets) = (&self.chunks, &self.tickets);
        let store = &mut self.entities.store;
        store.follow(|chunk| listed(chunks, tickets, chunk));
    }

    /// The entity part of the level tick: visibility of those that changed section
    /// (`ChunkMap.tick`), the entities of the ticking list, then what is sent of them.
    pub(super) fn tick_entities(&mut self) {
        self.prime_lit_tnt();
        let reach = self.entity_reach();
        for entry in self.entities.store.live_mut() {
            let position = entry.entity.body().position;
            if entry.tracked.moved_to(position) {
                show_to_all(
                    &mut self.players,
                    reach,
                    (&entry.entity, &mut entry.tracked),
                );
            }
        }

        self.bring_back_tridents();
        let followers = self.followers();
        self.push_gliders();
        let targets = self.targets();
        let (game_time, darken) = (self.time, self.sky_darken());
        let sea_level = self.sea_level();
        let peaceful = self.rules.difficulty == Difficulty::Peaceful;
        let edges = self.border.edges();
        self.tire_monsters();
        self.rain_on_blazes();
        self.entities.store.day_time = self.day_time();
        self.entities.store.dimension = self.dimension;
        let customers = self.players.iter();
        self.entities.store.customers = customers
            .filter_map(|(&id, playing)| Some((playing.trading()?, id)))
            .collect();
        let (min_y, max_y) = (self.min_y(), self.max_y());
        let mut pass = self.entities.store.begin_tick();
        loop {
            let (chunks, tickets) = (&self.chunks, &self.tickets);
            let entities = &mut self.entities;
            let around = Surroundings {
                followers: &followers,
                min_y,
                max_y,
                game_time,
                targets: &targets,
                darken,
                sea_level,
                fast_lava: self.dimension == 1,
                griefing: self.game_rules.values.mob_griefing,
                peaceful,
                difficulty: self.rules.difficulty as u8,
                simulated: &|chunk| ticks(chunks, tickets, chunk),
            };
            let at = entities.store.resume(
                &mut pass,
                &View::new(chunks).bordered(edges),
                &mut self.collider,
                &mut entities.random,
                &around,
                |chunk| listed(chunks, tickets, chunk),
            );
            let Some(at) = at else {
                break;
            };
            if !self.check_frame(at)
                && !self.burn_armor_stand(at)
                && !self.explode_tnt(at)
                && !self.rocket_event(at)
                && !self.bobber_event(at)
                && !self.tick_item_spawner(at)
            {
                self.settle_falling(at);
            }
            let (chunks, tickets) = (&self.chunks, &self.tickets);
            self.entities
                .store
                .settled(&mut pass, at, |chunk| listed(chunks, tickets, chunk));
        }
        // `Projectile.onHit`: whatever flies sends back what it meets, before its own hit.
        // In the order they flew: one sent back before its turn meets nobody where it was going.
        let mut turned = Vec::new();
        for (by, owner, target) in std::mem::take(&mut pass.met) {
            if !turned.contains(&by) && self.redirect_fireball(target, owner) {
                turned.push(target);
            }
        }
        let gone = pass.gone;
        self.sound_mobs();
        self.graze_mobs();
        self.lay_eggs();
        self.harm_items();
        self.harm_mobs();
        // After their tick and its harm: what the sun sets alight is first hurt in the next one.
        self.burn_monsters();
        self.temper_mobs();
        self.piglins_seek_gold();
        self.tend_endermen();
        self.mob_attacks();
        self.show_growth();
        self.bear_young();
        self.tell_the_dead(&gone);
        self.split_cubes(&gone);
        // Told as each went (`Entity.discard`), before any change is sent.
        self.remove_entities(&gone);
        self.tell_arrow_hits();
        self.strike_with_arrows();
        self.lose_pearls();
        self.break_thrown();
        self.burst_wind_charges();
        self.strike_with_fireballs();
        self.light_end_crystals();
        self.look_from_clouds();
        self.strike_lightning();
        self.sound_arrows();
        self.wash_out_arrows();
        self.douse_arrows();

        let (chunks, tickets) = (&self.chunks, &self.tickets);
        let mut updates = Vec::new();
        for entry in self.entities.store.live_mut() {
            let tracked = &mut entry.tracked;
            let changed = std::mem::take(&mut tracked.changed_section);
            let state = state(&entry.entity);
            let [x, _, z] = section(state.position);
            if !(changed || state.pushed || ticks(chunks, tickets, [x, z])) {
                continue;
            }
            tracked.announce(&mut entry.entity, &mut updates);
            tracked.send(&mut self.players, &mut updates);
        }
    }
}
