//! The client of the first rider moves the vehicle by itself (`handleMoveVehicle`,
//! `handlePaddleBoat`): the server takes it if it is not too far and nothing is in the way, else
//! it sends the client back to where the vehicle is.

use blazerod_data::Item;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::MoveVehicle;

use crate::boat::Boat;
use crate::collision::{Bounds, Mover};
use crate::game::expel::only_air;
use crate::game::movement::View;
use crate::game::{Game, InvalidMovement, encoded, wrap_degrees};
use crate::inventory::Slot;
use crate::mob::Mob;

/// `clampHorizontal`, `clampVertical`.
const FARTHEST: [f64; 3] = [3.0e7, 2.0e7, 3.0e7];
/// The square of how much farther than expected a vehicle may be moved within a tick.
const TOO_FAST: f64 = 100.0;
/// A rider who takes themselves for the steerer is corrected after this many ticks, or at
/// once from farther than a block.
const STRAY_TICKS: i64 = 20;
/// The square of how far from the asked place a collision may leave it.
const WRONG: f64 = 0.0625;

/// What is seen of a move a client asks for.
struct Seen {
    rests: bool,
    refused: bool,
    floats: bool,
}

impl Game {
    /// The boat which `id` steers: only the one in the first seat does.
    pub(in crate::game) fn steered(&self, id: i32) -> Option<&Boat> {
        let playing = self.players.get(&id)?;
        let boat = self.boats().get(playing.riding()?)?;
        (!boat.removed && boat.riders.first() == Some(&id)).then_some(boat)
    }

    pub(in crate::game) fn move_vehicle(
        &mut self,
        id: i32,
        position: [f64; 3],
        [yaw, pitch]: [f32; 2],
        on_ground: bool,
    ) -> Result<(), InvalidMovement> {
        if position.iter().any(|c| c.is_nan()) || !yaw.is_finite() || !pitch.is_finite() {
            return Err(InvalidMovement);
        }
        let Some(playing) = self.players.get(&id) else {
            return Ok(());
        };
        if playing.awaits_teleport() || !playing.client_loaded() {
            return Ok(());
        }
        let Some(boat) = self.steered(id) else {
            match self.steered_mob(id) {
                Some(mob) => self.move_mount(id, mob, position, yaw, on_ground),
                None => self.correct_stray(id, position),
            }
            return Ok(());
        };
        let target: [f64; 3] =
            std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let (vehicle, from) = (boat.id, boat.position);
        if let Some(playing) = self.players.get_mut(&id) {
            playing.charge_vehicle(from, target, &mut self.load);
        }
        let Some(boat) = self.boats().get(vehicle) else {
            return Ok(());
        };
        let squared = |v: [f64; 3]| v.iter().map(|c| c * c).sum::<f64>();
        let gone: [f64; 3] = std::array::from_fn(|a| target[a] - boat.tick_start[a]);
        if squared(gone) - squared(boat.velocity) > TOO_FAST {
            self.send_back(id, vehicle);
            return Ok(());
        }
        let (bounds, mover) = (boat.body.bounds(), boat.body.mover());
        let (was_on_ground, rested) = (boat.on_ground, boat.rests);
        let seen = self.check_move(bounds, mover, (was_on_ground, rested), [from, target]);
        if let Some(boat) = self.entities.store.get_mut::<Boat>(vehicle) {
            boat.rests = seen.rests;
        }
        if seen.refused {
            self.send_back(id, vehicle);
            return Ok(());
        }
        let Some(boat) = self.entities.store.get_mut::<Boat>(vehicle) else {
            return Ok(());
        };
        boat.position = target;
        boat.yaw = wrap_degrees(yaw);
        boat.on_ground = on_ground;
        if let Some(playing) = self.players.get_mut(&id) {
            playing.watch.vehicle_floating = seen.floats;
        }
        Ok(())
    }

    /// `handleMoveVehicle`'s look at where a vehicle of `bounds` is to go.
    fn check_move(
        &mut self,
        bounds: Bounds,
        mover: Mover,
        (was_on_ground, rested): (bool, bool),
        [from, target]: [[f64; 3]; 2],
    ) -> Seen {
        let squared = |v: [f64; 3]| v.iter().map(|c| c * c).sum::<f64>();
        let wanted: [f64; 3] = std::array::from_fn(|a| target[a] - from[a]);
        let view = View::new(&self.chunks);
        let outcome = self
            .collider
            .movement(&view, mover, bounds, wanted, was_on_ground, 0.0);
        let mut moved = outcome.movement;
        // The border is a wall to who is within it (`collectColliders`), though not among what
        // one "newly enters".
        let within = self.border.holds_box(
            [bounds.min[0], bounds.min[2]],
            [bounds.max[0], bounds.max[2]],
        );
        if within {
            let [west, north, east, south] = self.border.edges();
            moved[0] = moved[0].clamp(west - bounds.min[0], east - bounds.max[0]);
            moved[2] = moved[2].clamp(north - bounds.min[2], south - bounds.max[2]);
        }
        // The height is the client of its (`handleMoveVehicle`).
        let off = squared([wanted[0] - moved[0], 0.0, wanted[2] - moved[2]]);
        let there = Bounds {
            min: std::array::from_fn(|a| bounds.min[a] + wanted[a]),
            max: std::array::from_fn(|a| bounds.max[a] + wanted[a]),
        };
        // One which is in a block already may move wrongly, but into nothing new
        // (`handleMoveVehicle`, which looks only at where it goes).
        let wrong = off > WRONG
            && !self
                .collider
                .touches(&view, Mover::default(), bounds.shrunk());
        Seen {
            rests: outcome.collision_below,
            refused: wrong || self.collider.touches_new(&view, bounds, there),
            // `noBlocksAround`, `clientVehicleIsFloating`: the height asked for, and nothing
            // under.
            floats: wanted[1] >= -0.03125 && !rested && only_air(&view, there.min, there.max),
        }
    }

    /// The saddled strider which `id` steers: who sits first on it and holds the stick.
    pub(in crate::game) fn steered_mob(&self, id: i32) -> Option<i32> {
        let playing = self.players.get(&id)?;
        let vehicle = playing.riding()?;
        let mob = self.mobs().get(vehicle)?;
        let first = mob.riders.first() == Some(&id);
        let stick = [false, true].into_iter().any(|offhand| {
            let slot = playing.hand_slot(offhand);
            matches!(&playing.player.inventory().slots[slot],
                Slot::Stack(stack) if stack.kind.item == Item::WARPED_FUNGUS_ON_A_STICK)
        });
        (first && stick && mob.is_strider() && mob.saddled() && !mob.dead()).then_some(vehicle)
    }

    /// `getControllingPassenger`, looked at each tick for a player on a creature.
    pub(in crate::game) fn take_the_reins(&mut self, id: i32, vehicle: i32) {
        let steered = self.steered_mob(id) == Some(vehicle);
        if let Some(mob) = self.entities.store.get_mut::<Mob>(vehicle) {
            mob.strider.steered = steered;
            mob.strider.tick_start = mob.body.position;
        }
        // One who puts the stick away moves nothing, and is not taken to float.
        if !steered
            && self.mobs().get(vehicle).is_some()
            && let Some(playing) = self.players.get_mut(&id)
        {
            playing.watch.vehicle_floating = false;
        }
    }

    fn move_mount(&mut self, id: i32, vehicle: i32, position: [f64; 3], yaw: f32, on_ground: bool) {
        let target: [f64; 3] =
            std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let Some(mob) = self.mobs().get(vehicle) else {
            return;
        };
        let (from, start) = (mob.position, mob.strider.tick_start);
        let (bounds, mover) = (mob.body.bounds(), mob.body.mover());
        let (was_on_ground, rested) = (mob.on_ground, mob.strider.rests);
        if let Some(playing) = self.players.get_mut(&id) {
            playing.charge_vehicle(from, target, &mut self.load);
        }
        let gone: f64 = (0..3).map(|a| (target[a] - start[a]).powi(2)).sum();
        if gone > TOO_FAST {
            self.send_mount_back(id, vehicle);
            return;
        }
        let seen = self.check_move(bounds, mover, (was_on_ground, rested), [from, target]);
        if let Some(mob) = self.entities.store.get_mut::<Mob>(vehicle) {
            mob.strider.rests = seen.rests;
        }
        if seen.refused {
            self.send_mount_back(id, vehicle);
            return;
        }
        // A strider is no flying vehicle (`clientVehicleIsFloating`).
        if let Some(playing) = self.players.get_mut(&id) {
            playing.watch.vehicle_floating = seen.floats;
        }
        if let Some(mob) = self.entities.store.get_mut::<Mob>(vehicle) {
            let yaw = wrap_degrees(yaw);
            mob.body.position = target;
            mob.body.on_ground = on_ground;
            (mob.yaw, mob.head_yaw, mob.control.body_yaw) = (yaw, yaw, yaw);
        }
        self.entity_moved(vehicle);
    }

    fn send_mount_back(&mut self, id: i32, vehicle: i32) {
        let Some(mob) = self.mobs().get(vehicle) else {
            return;
        };
        let [x, y, z] = mob.position;
        let packet = Clientbound::MoveVehicle(MoveVehicle {
            x,
            y,
            z,
            y_rot: mob.yaw,
            x_rot: 0.0,
        });
        if let Some(playing) = self.players.get_mut(&id)
            && let Ok(out) = encoded(&packet)
        {
            playing.out.push(out);
        }
    }

    /// A rider who moves a vehicle which is not theirs to steer is told where it is.
    fn correct_stray(&mut self, id: i32, position: [f64; 3]) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let Some(vehicle) = playing.riding() else {
            return;
        };
        let Some(boat) = self.boats().get(vehicle).filter(|boat| !boat.removed) else {
            return;
        };
        let away: f64 = (0..3)
            .map(|a| (position[a] - boat.position[a]).powi(2))
            .sum();
        if self.time - playing.travel.vehicle_reset <= STRAY_TICKS && away <= 1.0 {
            return;
        }
        self.send_back(id, vehicle);
        let time = self.time;
        if let Some(playing) = self.players.get_mut(&id) {
            playing.travel.vehicle_reset = time;
        }
    }

    /// Where the vehicle really is, to the client which steers it, or takes itself to.
    fn send_back(&mut self, id: i32, vehicle: i32) {
        let Some(boat) = self.boats().get(vehicle) else {
            return;
        };
        let [x, y, z] = boat.position;
        let packet = Clientbound::MoveVehicle(MoveVehicle {
            x,
            y,
            z,
            y_rot: boat.yaw,
            x_rot: 0.0,
        });
        if let Some(playing) = self.players.get_mut(&id)
            && let Ok(out) = encoded(&packet)
        {
            playing.out.push(out);
        }
    }

    pub(in crate::game) fn paddle(&mut self, id: i32, paddles: [bool; 2]) {
        let Some(vehicle) = self.steered(id).map(|boat| boat.id) else {
            return;
        };
        if let Some(boat) = self.entities.store.get_mut::<Boat>(vehicle)
            && boat.paddles != paddles
        {
            boat.paddles = paddles;
            boat.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests;
