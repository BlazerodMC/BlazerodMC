//! Creatures which sit in boats and carts (`Entity.startRiding`): read with their vehicle,
//! seated at each tick, written within its entry, taken up when touched and set down when it
//! goes.

use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};

use super::Game;
use super::entities::ticks;
use super::riding::{SEATS, seat_point};
use crate::boat::{has_chest, is_boat};
use crate::collision::Bounds;
use crate::entities::{Entity, Store, section};
use crate::mob::{Mob, Species};

/// Whether the entry is of a boat or a cart which holds riders.
pub(super) fn carries(data: &Compound) -> bool {
    let vehicle = match data.get("id") {
        Some(Tag::String(id)) => {
            let id = id.to_string_lossy();
            is_boat(&id) || id == EntityType::MINECART.name() || Species::of(&id).is_some()
        }
        _ => false,
    };
    vehicle && data.get("Passengers").is_some()
}

/// An entry without those who sit in it.
fn bare(data: &Compound) -> Compound {
    let mut bare = Compound::new();
    for (key, value) in data.iter() {
        if key.to_string_lossy() != "Passengers" {
            bare.insert(key.clone(), value.clone());
        }
    }
    bare
}

fn compound(tag: &Tag) -> Option<Compound> {
    match tag {
        Tag::Compound(compound) => Some(compound.clone()),
        _ => None,
    }
}

/// `ridingOffset`: how far under the seat the feet of a creature are.
fn sinks(kind: EntityType, baby: bool) -> f64 {
    match kind {
        // `BABY_DIMENSIONS` of a zombie has a seat of its own.
        EntityType::ZOMBIE
        | EntityType::HUSK
        | EntityType::DROWNED
        | EntityType::ZOMBIE_VILLAGER
        | EntityType::ZOMBIFIED_PIGLIN
            if baby =>
        {
            -0.1875
        }
        EntityType::ZOMBIE
        | EntityType::HUSK
        | EntityType::DROWNED
        | EntityType::ZOMBIE_VILLAGER
        | EntityType::ZOMBIFIED_PIGLIN
        | EntityType::PIGLIN
        | EntityType::SKELETON
        | EntityType::STRAY
        | EntityType::BOGGED => f64::from(-0.7_f32),
        _ => 0.0,
    }
}

/// The riders of `entity` which are creatures.
pub(super) fn mob_riders<'a>(
    store: &'a Store,
    entity: &'a Entity,
) -> impl Iterator<Item = i32> + 'a {
    let riders = match entity {
        Entity::Boat(boat) => boat.riders.as_slice(),
        Entity::Minecart(cart) => cart.riders.as_slice(),
        Entity::Mob(mob) => mob.riders.as_slice(),
        _ => &[],
    };
    riders
        .iter()
        .copied()
        .filter(|&id| store.get::<Mob>(id).is_some())
}

/// Everybody who sits on `entity`, and on those, all the way up.
pub(super) fn all_riders(store: &Store, entity: &Entity) -> Vec<i32> {
    let mut found: Vec<i32> = mob_riders(store, entity).collect();
    let mut at = 0;
    while let Some(&id) = found.get(at) {
        if let Some(mob) = store.get::<Mob>(id) {
            found.extend(mob.riders.iter().copied());
        }
        at += 1;
    }
    found
}

/// `entry` with who sits in it: the creatures of `riders`, each with its own, then `stowed`.
fn with_riders(
    store: &Store,
    mut entry: Compound,
    riders: &[i32],
    stowed: &[Compound],
) -> Compound {
    let seated = riders
        .iter()
        .filter_map(|&id| store.get::<Mob>(id))
        .map(|mob| with_riders(store, mob.save(), &mob.riders, &[]));
    let mut passengers: Vec<Tag> = seated
        .chain(stowed.iter().cloned())
        .map(Tag::Compound)
        .collect();
    // Those a creature could not seat are still among its tags.
    if let Some(Tag::List(kept)) = entry.get("Passengers") {
        passengers.extend(kept.iter().cloned());
    }
    if !passengers.is_empty() {
        entry.insert("Passengers", Tag::List(passengers));
    }
    entry
}

/// The entry of `entity`, its riders within (`saveWithoutId`).
pub(super) fn save_with_riders(store: &Store, entity: &Entity) -> Compound {
    let (riders, stowed) = match entity {
        Entity::Boat(boat) => (boat.riders.as_slice(), boat.stowed.as_slice()),
        Entity::Minecart(cart) => (cart.riders.as_slice(), cart.stowed.as_slice()),
        Entity::Mob(mob) => (mob.riders.as_slice(), &[][..]),
        _ => (&[][..], &[][..]),
    };
    with_riders(store, entity.save(), riders, stowed)
}

impl Game {
    /// Who sits in `vehicle`, and what says that it has changed.
    fn seats_of(&mut self, vehicle: i32) -> Option<(&mut Vec<i32>, &mut bool)> {
        let store = &mut self.entities.store;
        if store.get::<crate::boat::Boat>(vehicle).is_some() {
            let boat = store.get_mut::<crate::boat::Boat>(vehicle)?;
            return Some((&mut boat.riders, &mut boat.riders_changed));
        }
        if store.get::<Mob>(vehicle).is_some() {
            let mob = store.get_mut::<Mob>(vehicle)?;
            return Some((&mut mob.riders, &mut mob.riders_changed));
        }
        let cart = store.get_mut::<crate::minecart::Minecart>(vehicle)?;
        Some((&mut cart.riders, &mut cart.riders_changed))
    }

    /// A boat or a cart with its riders enters the world. Given back whole if the vehicle is
    /// of a kind we cannot hold.
    pub(super) fn enter_vehicle(&mut self, data: Compound) -> Option<Compound> {
        let bare = bare(&data);
        let spare = self.random_uuid();
        let id = self.last_entity_id + 1;
        let Some(entity) = Entity::load(id, &bare, spare) else {
            return Some(data);
        };
        if self.entities.store.holds(entity.uuid()) {
            log::warn!(
                "UUID of added entity already exists: {:032x}",
                entity.uuid()
            );
            return None;
        }
        self.last_entity_id += 1;
        let place = entity.body().position;
        self.add_entity(entity);
        let stowed = self.seat_all(id, place, data.get("Passengers"));
        match self.entities.store.get_mut::<crate::boat::Boat>(id) {
            Some(boat) => boat.stowed = stowed,
            None => {
                if let Some(cart) = self.entities.store.get_mut::<crate::minecart::Minecart>(id) {
                    cart.stowed = stowed;
                } else if let Some(mob) = self.entities.store.get_mut::<Mob>(id)
                    && !stowed.is_empty()
                {
                    let stowed = stowed.into_iter().map(Tag::Compound).collect();
                    mob.set_tag("Passengers", Tag::List(stowed));
                }
            }
        }
        None
    }

    /// The creatures of `riders` are made and seated in `vehicle`, each with its own on it.
    /// Returns those of a kind we cannot hold.
    fn seat_all(&mut self, vehicle: i32, place: [f64; 3], riders: Option<&Tag>) -> Vec<Compound> {
        let riders = match riders {
            Some(Tag::List(riders)) => riders.as_slice(),
            _ => &[],
        };
        let mut unheld = Vec::new();
        for rider in riders {
            let Tag::Compound(rider) = rider else {
                continue;
            };
            let spare = self.random_uuid();
            let mob = Mob::load(self.last_entity_id + 1, &bare(rider), spare);
            let Some(mut mob) = mob else {
                unheld.push(rider.clone());
                continue;
            };
            if self.entities.store.holds(mob.uuid) {
                continue;
            }
            self.last_entity_id += 1;
            let id = mob.id;
            // Filed with its vehicle: it may have no place of its own, as from a command.
            mob.body.position = place;
            self.add_entity(mob);
            self.sit(id, vehicle);
            let left = self.seat_all(id, place, rider.get("Passengers"));
            if !left.is_empty()
                && let Some(mob) = self.entities.store.get_mut::<Mob>(id)
            {
                let left = left.into_iter().map(Tag::Compound).collect();
                mob.set_tag("Passengers", Tag::List(left));
            }
        }
        unheld
    }

    /// `startRiding` of a creature.
    pub(super) fn sit(&mut self, mob: i32, vehicle: i32) {
        let Some((riders, changed)) = self.seats_of(vehicle) else {
            return;
        };
        riders.push(mob);
        *changed = true;
        if let Some(mob) = self.entities.store.get_mut::<Mob>(mob) {
            mob.vehicle = Some(vehicle);
            mob.reseated = true;
        }
        self.seat(vehicle);
    }

    /// The creatures of `vehicle` are put where their seats are.
    fn seat(&mut self, vehicle: i32) {
        let Some((riders, _)) = self.seats_of(vehicle) else {
            return;
        };
        let mates = riders.clone();
        let vehicle_mob = self.mobs().get(vehicle);
        let warm = vehicle_mob.is_some_and(|mob| mob.is_strider() && !mob.strider.cold);
        for &id in &mates {
            let sitter = self.mobs().get(id);
            let Some((kind, baby)) = sitter.map(|mob| (mob.species.kind, mob.baby())) else {
                continue;
            };
            let Some([x, y, z]) = seat_point(self, vehicle, id, kind) else {
                continue;
            };
            let at = [x, y + sinks(kind, baby), z];
            if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
                mob.body.position = at;
                mob.warmed = warm;
                if mob.mates != mates {
                    mob.mates.clone_from(&mates);
                    mob.reseated = true;
                }
            }
            self.entity_moved(id);
        }
    }

    /// Before the entities tick: the creatures follow their seats, a boat learns whether a
    /// player rows it, and what is touched is taken up.
    pub(super) fn seat_creatures(&mut self) {
        let boats: Vec<i32> = self.boats().iter().map(|boat| boat.id).collect();
        for id in boats {
            let first = self.boats().get(id).and_then(|boat| boat.riders.first());
            let manned = first.is_some_and(|first| self.players.contains_key(first));
            let Some(boat) = self.entities.store.get_mut::<crate::boat::Boat>(id) else {
                continue;
            };
            boat.manned = manned;
            // `ejectPassengers`: long enough under water, everybody is out.
            if boat.swamped() {
                let top = boat.body.bounds().max[1];
                self.set_out(id, top);
            } else {
                self.take_up_into_boat(id);
            }
            self.seat(id);
        }
        let mounts: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| !mob.riders.is_empty())
            .map(|mob| mob.id)
            .collect();
        for id in mounts {
            self.seat(id);
        }
        let carts: Vec<i32> = self.minecarts().iter().map(|cart| cart.id).collect();
        for id in carts {
            self.take_up_into_cart(id);
            self.seat(id);
        }
    }

    /// Whether the chunk of `position` ticks: nothing is taken up elsewhere.
    fn takes_up_at(&self, [x, _, z]: [f64; 3]) -> bool {
        let chunk = [x, z].map(|c| (c.floor() as i32) >> 4);
        ticks(&self.chunks, &self.tickets, chunk)
    }

    /// The creatures whose box meets `within` and who sit nowhere, looked for in the sections
    /// around, in their order.
    fn loose_creatures(&mut self, within: Bounds, widest: f64) -> Vec<i32> {
        let mut found = Vec::new();
        self.entities.store.find(
            section(within.min.map(|c| c - 2.0)),
            section(within.max.map(|c| c + 2.0)),
            None,
            |_, entity| {
                let Entity::Mob(mob) = entity else {
                    return false;
                };
                let other = mob.body.bounds();
                !mob.removed
                    && !mob.dead()
                    && mob.vehicle.is_none()
                    && mob.body.half_width() * 2.0 < widest
                    && (0..3).all(|a| other.min[a] < within.max[a] && other.max[a] > within.min[a])
            },
            &mut found,
        );
        let store = &mut self.entities.store;
        found
            .into_iter()
            .map(|at| store.entry_mut(at).entity.id())
            .collect()
    }

    /// The push of `AbstractBoat.tick`: a boat which no player rows takes creatures up.
    fn take_up_into_boat(&mut self, id: i32) {
        let Some(boat) = self.boats().get(id) else {
            return;
        };
        let seats = if has_chest(boat.kind.name()) {
            1
        } else {
            SEATS
        };
        let free = seats.saturating_sub(boat.riders.len() + boat.stowed.len());
        if boat.removed || boat.manned || free == 0 || self.mobs().is_empty() {
            return;
        }
        // `canAddPassenger`: not with its top in water.
        let [x, y, z] = boat.position;
        let under = self.water_at([x, y + boat.body.height(), z]);
        if under || !self.takes_up_at(boat.position) {
            return;
        }
        let mut near = boat.body.bounds();
        (near.min, near.max) = (
            [near.min[0] - 0.2, near.min[1] + 0.01, near.min[2] - 0.2],
            [near.max[0] + 0.2, near.max[1] - 0.01, near.max[2] + 0.2],
        );
        let width = boat.body.half_width() * 2.0;
        for mob in self.loose_creatures(near, width).into_iter().take(free) {
            self.sit(mob, id);
        }
    }

    /// `pushAndPickupEntities`: a cart which rolls takes one creature up.
    fn take_up_into_cart(&mut self, id: i32) {
        let Some(cart) = self.minecarts().get(id) else {
            return;
        };
        let [vx, _, vz] = cart.velocity;
        let empty = cart.riders.is_empty() && cart.stowed.is_empty();
        let rolls = vx * vx + vz * vz >= 0.01;
        if cart.removed
            || !empty
            || !rolls
            || self.mobs().is_empty()
            || !self.takes_up_at(cart.position)
        {
            return;
        }
        let mut near = cart.body.bounds();
        (near.min[0], near.max[0]) = (near.min[0] - 0.2, near.max[0] + 0.2);
        (near.min[2], near.max[2]) = (near.min[2] - 0.2, near.max[2] + 0.2);
        if let Some(&mob) = self.loose_creatures(near, f64::INFINITY).first() {
            self.sit(mob, id);
        }
    }

    /// Before `id` leaves the world: a rider gives its seat up, and a vehicle sets down
    /// who sits in it.
    pub(super) fn leave_seats(&mut self, id: i32) {
        if let Some(vehicle) = self.mobs().get(id).and_then(|mob| mob.vehicle)
            && let Some((riders, changed)) = self.seats_of(vehicle)
        {
            riders.retain(|&rider| rider != id);
            *changed = true;
        }
        let mount = self.mobs().get(id).map(|mob| mob.position[1]);
        let floor = match (self.boats().get(id), self.minecarts().get(id), mount) {
            (Some(boat), ..) => boat.position[1],
            (None, Some(cart), _) => cart.position[1],
            (None, None, Some(y)) => y,
            (None, None, None) => return,
        };
        self.set_out(id, floor);
    }

    /// Everybody but the players out of `vehicle`, no lower than `floor`: a short one sits
    /// with its feet under its seat (`dismountVehicle`).
    fn set_out(&mut self, vehicle: i32, floor: f64) {
        let store = &mut self.entities.store;
        let (riders, stowed, position) =
            if let Some(boat) = store.get_mut::<crate::boat::Boat>(vehicle) {
                let stowed = std::mem::take(&mut boat.stowed);
                (boat.riders.clone(), stowed, boat.position)
            } else if let Some(cart) = store.get_mut::<crate::minecart::Minecart>(vehicle) {
                let stowed = std::mem::take(&mut cart.stowed);
                (cart.riders.clone(), stowed, cart.position)
            } else if let Some(mob) = store.get_mut::<Mob>(vehicle) {
                let stowed = match mob.tag("Passengers") {
                    Some(Tag::List(kept)) => kept.iter().filter_map(compound).collect(),
                    _ => Vec::new(),
                };
                (mob.riders.clone(), stowed, mob.position)
            } else {
                return;
            };
        for rider in riders {
            let Some(mob) = self.entities.store.get_mut::<Mob>(rider) else {
                continue;
            };
            mob.vehicle = None;
            mob.mates.clear();
            mob.warmed = false;
            mob.reseated = true;
            mob.body.position[1] = mob.body.position[1].max(floor);
            self.entity_moved(rider);
            if let Some((seated, changed)) = self.seats_of(vehicle) {
                seated.retain(|&other| other != rider);
                *changed = true;
            }
        }
        if !stowed.is_empty() {
            self.set_down(position, stowed);
        }
    }

    /// Riders we cannot hold stay in the file of the chunk where their vehicle was.
    fn set_down(&mut self, position: [f64; 3], riders: Vec<Compound>) {
        let riders = riders.into_iter().map(|mut rider| {
            let at = position.map(Tag::Double).to_vec();
            rider.insert("Pos", Tag::List(at));
            rider
        });
        self.keep_unheld(position, riders.collect());
    }
}

#[cfg(test)]
mod tests;
