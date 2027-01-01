//! Who sits in what (`Entity.startRiding`, `stopRiding`): a player in a seat of a boat.
//! [`Playing::riding`] is the one place which says it.

use blazerod_data::{CustomStat, EntityType, Fluid};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::SetPassengers;
use blazerod_protocol::{List, VarInt};
use blazerod_world::save::GameType;
use blazerod_worldgen::mth::{cos, sin};

use super::movement::View;
use super::{Game, Out, Playing, encoded};
use crate::block::{Direction, horizontal};
use crate::boat::{Boat, has_chest};
use crate::collision::{BlockView, Bounds, Mover};
use crate::entities::Entity;
use crate::entity_data::SHIFT;
use crate::minecart::Minecart;
use crate::mob::Mob;

/// `getMaxPassengers`.
pub(super) const SEATS: usize = 2;
/// `Avatar.DEFAULT_VEHICLE_ATTACHMENT`: how far over their feet a player sits.
const SITS: f64 = 0.6;
/// How far beyond the reach an entity is used.
const BEYOND: f64 = 3.0;
/// `getDismountPoses`: standing, crouching, swimming.
const HEIGHTS: [f64; 3] = [1.8, 1.5, 0.6];
/// The width of a player.
const WIDE: f64 = 0.6;

pub(super) fn passengers(vehicle: i32, riders: &[i32]) -> Clientbound<'static> {
    Clientbound::SetPassengers(SetPassengers {
        vehicle: VarInt(vehicle),
        passengers: List(riders.iter().map(|&id| VarInt(id)).collect()),
    })
}

/// Where the feet of who sits in a minecart are (`passengerAttachments`).
fn cart_seat(cart: &Minecart) -> [f64; 3] {
    let [x, y, z] = cart.position;
    [x, y + f64::from(0.1875_f32) - SITS, z]
}

/// The point of the seat of `rider`, of the type `kind`, in the vehicle of `vehicle`.
pub(super) fn seat_point(
    game: &Game,
    vehicle: i32,
    rider: i32,
    kind: EntityType,
) -> Option<[f64; 3]> {
    if let Some(mob) = game.mobs().get(vehicle) {
        let [x, y, z] = mob.position;
        // On its top; `Strider.BABY_DIMENSIONS` puts it a little lower.
        let up = match mob.is_strider() && mob.baby() {
            true => f64::from(0.656_25_f32),
            false => mob.body.height(),
        };
        return Some([x, y + up, z]);
    }
    if let Some(cart) = game.minecarts().get(vehicle) {
        let [x, y, z] = cart.position;
        // `LOWERED_PASSENGER_ATTACHMENT`: a villager sits on the floor of a cart.
        let lowered = kind == EntityType::VILLAGER || kind == EntityType::WANDERING_TRADER;
        let up = if lowered { 0.0 } else { f64::from(0.1875_f32) };
        return Some([x, y + up, z]);
    }
    let [x, y, z] = seat(game.boats().get(vehicle)?, rider);
    Some([x, y + SITS, z])
}

/// Where the feet of `rider` are on `boat` (`positionRider`, `getPassengerAttachmentPoint`).
fn seat(boat: &Boat, rider: i32) -> [f64; 3] {
    // Alone in the middle, or ahead of a chest; else the first ahead and the second behind.
    let along = match boat.riders.iter().position(|&other| other == rider) {
        _ if has_chest(boat.kind.name()) => f64::from(0.15_f32),
        _ if boat.riders.len() < 2 => 0.0,
        Some(0) => f64::from(0.2_f32),
        _ => f64::from(-0.6_f32),
    };
    // `rideHeight`: higher on a raft.
    let part = match boat.kind.name().ends_with("_raft") {
        true => 0.888_888_9_f32,
        false => 1.0 / 3.0,
    };
    let height = f64::from(boat.body.height() as f32 * part);
    let yaw = boat.yaw * (std::f32::consts::PI / 180.0);
    let [x, y, z] = boat.position;
    [
        x - along * f64::from(sin(yaw)),
        y + height - SITS,
        z + along * f64::from(cos(yaw)),
    ]
}

impl Playing {
    /// What the player sits in: nobody glides, walks or flies meanwhile.
    pub(super) fn riding(&self) -> Option<i32> {
        self.vehicle
    }

    /// The way the keys held point, over the ground (`getInputVector`).
    fn move_intent(&self) -> [f64; 2] {
        let axis = |plus: bool, minus: bool| f64::from(i8::from(plus) - i8::from(minus));
        let keys = self.keys;
        let mut left = axis(keys.left, keys.right);
        let mut forward = axis(keys.forward, keys.backward);
        let length = left.hypot(forward);
        if length > 1.0 {
            (left, forward) = (left / length, forward / length);
        }
        let yaw = self.player.yaw * (std::f32::consts::PI / 180.0);
        let [sin, cos] = [f64::from(sin(yaw)), f64::from(cos(yaw))];
        [left * cos - forward * sin, forward * cos + left * sin]
    }
}

impl Game {
    /// `stopRiding`: out of the seat, if in one, which the one who leaves it is told of at once
    /// (`ServerPlayer.removeVehicle`), before being put anywhere else.
    pub(super) fn get_off(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(vehicle) = playing.vehicle.take() else {
            return;
        };
        playing.watch.vehicle_floating = false;
        if let Some(mob) = self.entities.store.get_mut::<Mob>(vehicle) {
            mob.strider.steered = false;
        }
        if let Some(cart) = self.entities.store.get_mut::<Minecart>(vehicle) {
            cart.riders.retain(|&rider| rider != id);
            cart.riders_changed = true;
            cart.intent = [0.0; 2];
            playing
                .out
                .extend(encoded(&passengers(vehicle, &cart.riders)).ok());
        }
        if let Some(mob) = self.entities.store.get_mut::<Mob>(vehicle) {
            mob.riders.retain(|&rider| rider != id);
            mob.riders_changed = true;
            playing
                .out
                .extend(encoded(&passengers(vehicle, &mob.riders)).ok());
        }
        if let Some(boat) = self.entities.store.get_mut::<Boat>(vehicle) {
            boat.riders.retain(|&rider| rider != id);
            boat.riders_changed = true;
            playing
                .out
                .extend(encoded(&passengers(vehicle, &boat.riders)).ok());
            // Nobody left to pull the oars.
            if boat.riders.is_empty() && boat.paddles != [false; 2] {
                boat.paddles = [false; 2];
                boat.dirty = true;
            }
        }
    }

    /// The player `id`, who came through a portal with the vehicle `uuid`, sits in it again,
    /// before what is not a player (`Entity.startRiding` after `teleportCrossDimension`).
    pub(super) fn sit_again(&mut self, id: i32, uuid: u128) {
        let Some(vehicle) = self.entities.store.by_uuid(uuid).map(Entity::id) else {
            return;
        };
        let players = &self.players;
        let place = |riders: &mut Vec<i32>| {
            let others = riders.iter().position(|other| !players.contains_key(other));
            riders.insert(others.unwrap_or(riders.len()), id);
        };
        let at = if let Some(cart) = self.entities.store.get_mut::<Minecart>(vehicle) {
            place(&mut cart.riders);
            cart.riders_changed = true;
            cart_seat(cart)
        } else if let Some(boat) = self.entities.store.get_mut::<Boat>(vehicle) {
            place(&mut boat.riders);
            boat.riders_changed = true;
            boat.tick_start = boat.position;
            seat(boat, id)
        } else {
            return;
        };
        if let Some(playing) = self.players.get_mut(&id) {
            playing.player.position = at;
            playing.teleport();
            playing.vehicle = Some(vehicle);
        }
    }

    /// Where a rider is saved: on top of what they sit in, as their seat may be in the ground.
    /// Vanilla saves the vehicle with them, which is not done yet.
    pub(super) fn ashore(&self, id: i32) -> Option<[f64; 3]> {
        let vehicle = self.players.get(&id)?.riding()?;
        let body = match (self.minecarts().get(vehicle), self.mobs().get(vehicle)) {
            (Some(cart), _) => &cart.body,
            (None, Some(mob)) => &mob.body,
            (None, None) => &self.boats().get(vehicle)?.body,
        };
        let [x, _, z] = body.position;
        Some([x, body.bounds().max[1], z])
    }

    /// `Minecart.interact`: the one seat, for who does not sneak.
    pub(super) fn board_cart(&mut self, id: i32, target: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let Some(cart) = self.minecarts().get(target) else {
            return;
        };
        let [x, _, z] = cart.position;
        let held = self.border.holds_block(x.floor() as i32, z.floor() as i32);
        if cart.removed
            || !held
            || !cart.riders.is_empty()
            || playing.body.data.flag(SHIFT)
            || playing.player.game_mode == GameType::Spectator
            || playing.player.health <= 0.0
            || !playing.reaches_to_use(&cart.body.bounds(), BEYOND)
        {
            return;
        }
        self.get_off(id);
        let Some(cart) = self.entities.store.get_mut::<Minecart>(target) else {
            return;
        };
        cart.riders.push(id);
        cart.riders_changed = true;
        let at = cart_seat(cart);
        if let Some(playing) = self.players.get_mut(&id) {
            playing.player.position = at;
            playing.player.fall_distance = 0.0;
            playing.teleport();
            playing.vehicle = Some(target);
        }
    }

    /// `Player.startRiding` of a saddled creature.
    pub(super) fn board_mob(&mut self, id: i32, target: i32) {
        let Some(mob) = self.mobs().get(target) else {
            return;
        };
        let [x, y, z] = mob.position;
        // `Strider.canAddPassenger`: not with its eyes in lava.
        let eyes = self.chunks.block_state(
            x.floor() as i32,
            (y + mob.eye_height()).floor() as i32,
            z.floor() as i32,
        );
        if mob.dead() || eyes.is_some_and(|state| state.fluid().name().ends_with("lava")) {
            return;
        }
        let at = [x, y + mob.body.height() - SITS, z];
        self.get_off(id);
        let Some(mob) = self.entities.store.get_mut::<Mob>(target) else {
            return;
        };
        mob.riders.push(id);
        mob.riders_changed = true;
        if let Some(playing) = self.players.get_mut(&id) {
            playing.player.position = at;
            playing.player.fall_distance = 0.0;
            playing.teleport();
            playing.vehicle = Some(target);
        }
    }

    /// `AbstractBoat.interact`: a seat for who uses the boat without sneaking.
    pub(super) fn board(&mut self, id: i32, target: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let Some(boat) = self.boats().get(target) else {
            return;
        };
        let bounds = boat.body.bounds();
        // `canAddPassenger`: not with its eyes, at its top, in water.
        let [x, y, z] = boat.position;
        let under = self.water_at([x, y + boat.body.height(), z]);
        let sneaks = playing.body.data.flag(SHIFT);
        let held = self.border.holds_block(x.floor() as i32, z.floor() as i32);
        if boat.removed
            || !held
            || playing.player.health <= 0.0
            || !playing.reaches_to_use(&bounds, BEYOND)
        {
            return;
        }
        let chest = has_chest(boat.kind.name());
        // A spectator sits nowhere, but looks into what has a menu (`Player.interactOn`).
        if playing.player.game_mode == GameType::Spectator {
            if chest {
                self.open_cargo(id, target);
            }
            return;
        }
        let seats = if chest { 1 } else { SEATS };
        let taken = boat.riders.len() + boat.stowed.len();
        let full = under || taken >= seats || playing.riding() == Some(target);
        // `AbstractChestBoat.interact`: the chest, for who sneaks or finds no room.
        if chest && (sneaks || full) {
            self.open_cargo(id, target);
            return;
        }
        if sneaks || full {
            return;
        }
        self.get_off(id);
        let Some(boat) = self.entities.store.get_mut::<Boat>(target) else {
            return;
        };
        // A player takes the first seat from what is not one.
        let players = &self.players;
        let first = boat.riders.first();
        match first.is_some_and(|first| !players.contains_key(first)) {
            true => boat.riders.insert(0, id),
            false => boat.riders.push(id),
        }
        boat.riders_changed = true;
        boat.tick_start = boat.position;
        let at = seat(boat, id);
        if let Some(playing) = self.players.get_mut(&id) {
            playing.player.position = at;
            playing.player.fall_distance = 0.0;
            playing.teleport();
            playing.vehicle = Some(target);
        }
    }

    /// Each tick: who sneaks, dies or is gone gets off, as all do from a boat which is broken;
    /// the others follow their seat.
    pub(super) fn seat_riders(&mut self) {
        let seated: Vec<(i32, i32)> = self
            .players
            .iter()
            .filter_map(|(&id, playing)| Some((id, playing.riding()?)))
            .collect();
        for (id, vehicle) in seated {
            let Some(playing) = self.players.get(&id) else {
                continue;
            };
            let off = playing.body.data.flag(SHIFT)
                || playing.player.health <= 0.0
                || playing.player.game_mode == GameType::Spectator;
            // Where the seat is, and what the distance ridden counts as.
            let cart = self.minecarts().get(vehicle).filter(|cart| !cart.removed);
            let boat = self.boats().get(vehicle);
            let boat = boat.filter(|boat| !boat.removed && !boat.swamped());
            let mount = self.mobs().get(vehicle);
            let mount = mount.filter(|mob| !mob.removed && !mob.dead());
            let seat = match (cart, boat, mount) {
                (Some(cart), ..) => Some((cart_seat(cart), CustomStat::MINECART_ONE_CM)),
                (None, Some(boat), _) => Some((seat(boat, id), CustomStat::BOAT_ONE_CM)),
                (None, None, Some(mob)) => {
                    let [x, y, z] = mob.position;
                    let at = [x, y + mob.body.height() - SITS, z];
                    Some((at, CustomStat::STRIDER_ONE_CM))
                }
                (None, None, None) => None,
            };
            match seat {
                Some((at, stat)) if !off => {
                    if let Some(playing) = self.players.get_mut(&id) {
                        // `checkRidingStatistics`.
                        let from = playing.player.position;
                        let moved: f64 = (0..3).map(|a| (at[a] - from[a]).powi(2)).sum();
                        playing.count_scaled(stat, moved.sqrt(), 100.0);
                        // The chunks around them, and who sees them, follow.
                        playing.body.moved |= playing.player.position != at;
                        playing.player.position = at;
                        playing.player.fall_distance = 0.0;
                        let intent = playing.move_intent();
                        if let Some(cart) = self.entities.store.get_mut::<Minecart>(vehicle) {
                            cart.intent = intent;
                        }
                        self.take_the_reins(id, vehicle);
                    }
                }
                _ => self.dismount(id, vehicle),
            }
        }
    }

    /// Off, and set down beside what was ridden.
    pub(super) fn dismount(&mut self, id: i32, vehicle: i32) {
        let at = self.beside(id, vehicle);
        self.get_off(id);
        if let Some(at) = at
            && let Some(playing) = self.players.get_mut(&id)
        {
            playing.player.position = at;
            playing.teleport();
        }
    }

    /// `getDismountLocationForPassenger`: the floor where the player looks, past the side of the
    /// boat, and over the boat where there is none or water is under it. None for a boat which
    /// is gone, or one who is dead.
    fn beside(&mut self, id: i32, vehicle: i32) -> Option<[f64; 3]> {
        let playing = self.players.get(&id)?;
        if playing.player.health <= 0.0 {
            return None;
        }
        if self.minecarts().get(vehicle).is_some() {
            return self.beside_cart(vehicle);
        }
        if self.mobs().get(vehicle).is_some() {
            return self.beside_mob(id, vehicle);
        }
        let yaw = playing.player.yaw * (std::f32::consts::PI / 180.0);
        let boat = self.boats().get(vehicle)?;
        let [x, _, z] = boat.position;
        let top = boat.body.bounds().max[1];
        // `getCollisionHorizontalEscapeVector`, past the diagonal of the boat.
        let wide = boat.body.half_width() as f32 * 2.0 * std::f32::consts::SQRT_2;
        let away = (f64::from(wide) + WIDE + f64::from(1.0e-5_f32)) / 2.0;
        let [dx, dz] = [-sin(yaw), cos(yaw)];
        let most = dx.abs().max(dz.abs());
        let [tx, tz] = [
            x + f64::from(dx) * away / f64::from(most),
            z + f64::from(dz) * away / f64::from(most),
        ];
        let [cx, cy, cz] = [tx, top, tz].map(|c| c.floor() as i32);
        if !self.water_at([tx, f64::from(cy) - 0.5, tz]) {
            let floors = [cy, cy - 1].map(|y| Some(f64::from(y) + self.floor_of([cx, y, cz])?));
            for height in HEIGHTS {
                for floor in floors.into_iter().flatten() {
                    let at = [tx, floor, tz];
                    if self.free_for_a_player(at, height) {
                        return Some(at);
                    }
                }
            }
        }
        Some([x, top, z])
    }

    /// `getDismountLocationForPassenger` of a minecart: a floor in one of the cells around
    /// it, its sides first, else its top.
    fn beside_cart(&mut self, vehicle: i32) -> Option<[f64; 3]> {
        let cart = self.minecarts().get(vehicle)?;
        let [x, _, z] = cart.position;
        let top = cart.body.bounds().max[1];
        let [cx, cy, cz] = cart.position.map(|c| c.floor() as i32);
        // `getMotionDirection`.
        let mut forward = horizontal(cart.yaw);
        if cart.flipped {
            forward = forward.opposite();
        }
        let forward = forward.clockwise();
        let step = |direction: Direction| {
            let [dx, _, dz] = direction.from([0; 3]);
            [dx, dz]
        };
        let [right, back] = [forward.clockwise(), forward.opposite()];
        let left = right.opposite();
        let [f, b, r, l] = [forward, back, right, left].map(step);
        let both = |a: [i32; 2], b: [i32; 2]| [a[0] + b[0], a[1] + b[1]];
        let around = [r, l, both(b, r), both(b, l), both(f, r), both(f, l), b, f];
        // Standing, crouching and swimming, and the levels each may go to.
        let poses: [(f64, &[i32]); 3] = [(1.8, &[0, 1, -1]), (1.5, &[0, 1, -1]), (0.6, &[0, 1])];
        for (height, levels) in poses {
            for &level in levels {
                for [dx, dz] in around {
                    let cell = [cx + dx, cy + level, cz + dz];
                    let Some(floor) = self.floor_of(cell) else {
                        continue;
                    };
                    let at = [
                        f64::from(cell[0]) + 0.5,
                        f64::from(cell[1]) + floor,
                        f64::from(cell[2]) + 0.5,
                    ];
                    if self.free_for_a_player(at, height) {
                        return Some(at);
                    }
                }
            }
        }
        Some([x, top, z])
    }

    /// `Strider.getDismountLocationForPassenger`: a floor to one side of where the rider looks
    /// or another, from the top of the creature down, else its top.
    fn beside_mob(&mut self, id: i32, vehicle: i32) -> Option<[f64; 3]> {
        let playing = self.players.get(&id)?;
        let look = playing.player.yaw;
        let mob = self.mobs().get(vehicle)?;
        let [x, y, z] = mob.position;
        let top = mob.body.bounds().max[1];
        let wide = mob.body.half_width() as f32 * 2.0;
        let away = (f64::from(wide) + WIDE + f64::from(1.0e-5_f32)) / 2.0;
        let mut cells = Vec::new();
        for turn in [0.0, -22.5, 22.5, -45.0, 45.0] {
            let yaw = (look + turn) * (std::f32::consts::PI / 180.0);
            let [dx, dz] = [-sin(yaw), cos(yaw)];
            let most = f64::from(dx.abs().max(dz.abs()));
            let [tx, tz] = [
                x + f64::from(dx) * away / most,
                z + f64::from(dz) * away / most,
            ];
            let mut height = top;
            while height > y - 0.5 {
                let cell = [tx, height, tz].map(|c| c.floor() as i32);
                if !cells.contains(&cell) {
                    cells.push(cell);
                }
                height -= 1.0;
            }
        }
        for [cx, cy, cz] in cells {
            // Never into lava, which has a floor under it but no shape of its own.
            let cell = self.chunks.block_state(cx, cy, cz);
            if cell.is_some_and(|state| state.fluid().name().ends_with("lava")) {
                continue;
            }
            let Some(floor) = self.floor_of([cx, cy, cz]) else {
                continue;
            };
            let at = [
                f64::from(cx) + 0.5,
                f64::from(cy) + floor,
                f64::from(cz) + 0.5,
            ];
            if HEIGHTS.iter().any(|&h| self.free_for_a_player(at, h)) {
                return Some(at);
            }
        }
        Some([x, top, z])
    }

    /// `getBlockFloorHeight`: how high in the cell one stands, if on something there.
    fn floor_of(&self, [x, y, z]: [i32; 3]) -> Option<f64> {
        let view = View::new(&self.chunks);
        let top = |y| {
            let state = view.block_state(x, y, z)?;
            let shape = state.collision_shape().iter();
            shape.map(|b| b[4]).reduce(f64::max)
        };
        let floor = match top(y) {
            Some(here) => here,
            // What is under reaches up into the cell.
            None => top(y - 1).filter(|&below| below >= 1.0)? - 1.0,
        };
        (floor < 1.0).then_some(floor)
    }

    fn free_for_a_player(&mut self, [x, y, z]: [f64; 3], height: f64) -> bool {
        let half = WIDE / 2.0;
        let bounds = Bounds {
            min: [x - half, y, z - half],
            max: [x + half, y + height, z + half],
        };
        let view = View::new(&self.chunks);
        !self.collider.touches(&view, Mover::default(), bounds)
            && self.border.holds_block(x.floor() as i32, z.floor() as i32)
    }

    pub(super) fn water_at(&self, at: [f64; 3]) -> bool {
        let [x, y, z] = at.map(|c| c.floor() as i32);
        let state = self.chunks.block_state(x, y, z);
        state.is_some_and(|state| state.fluid() == Fluid::WATER)
    }

    /// Who sits in the vehicle of `id`, for one who has just been shown that player.
    pub(super) fn passengers_of_the_vehicle(&self, id: i32) -> Option<Out> {
        let vehicle = self.players.get(&id)?.riding()?;
        let riders = match (self.minecarts().get(vehicle), self.mobs().get(vehicle)) {
            (Some(cart), _) => &cart.riders,
            (None, Some(mob)) => &mob.riders,
            (None, None) => &self.boats().get(vehicle)?.riders,
        };
        encoded(&passengers(vehicle, riders)).ok()
    }
}

mod steering;

#[cfg(test)]
mod afloat;
#[cfg(test)]
mod cargo;
#[cfg(test)]
pub(super) mod tests;
