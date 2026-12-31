//! The client of the first rider moves the vehicle by itself (`handleMoveVehicle`,
//! `handlePaddleBoat`): the server takes it if it is not too far and nothing is in the way, else
//! it sends the client back to where the vehicle is.

use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::MoveVehicle;

use crate::boat::Boat;
use crate::collision::{Bounds, Mover};
use crate::game::movement::View;
use crate::game::{Game, InvalidMovement, encoded};

/// `clampHorizontal`, `clampVertical`.
const FARTHEST: [f64; 3] = [3.0e7, 2.0e7, 3.0e7];
/// The square of how much farther than expected a vehicle may be moved within a tick.
const TOO_FAST: f64 = 100.0;
/// The square of how far from the asked place a collision may leave it.
const WRONG: f64 = 0.0625;
/// What a box is shrunk by to tell what it is in from what it touches.
const SKIN: f64 = 1.0e-5;

impl Game {
    /// The boat which `id` steers: only the one in the first seat does.
    fn steered(&self, id: i32) -> Option<&Boat> {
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
            return Ok(());
        };
        let target: [f64; 3] =
            std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let (vehicle, from) = (boat.id, boat.position);
        let squared = |v: [f64; 3]| v.iter().map(|c| c * c).sum::<f64>();
        let gone: [f64; 3] = std::array::from_fn(|a| target[a] - boat.tick_start[a]);
        if squared(gone) - squared(boat.velocity) > TOO_FAST {
            self.send_back(id, vehicle);
            return Ok(());
        }
        let (bounds, mover) = (boat.body.bounds(), boat.body.mover());
        let was_on_ground = boat.on_ground;
        let wanted: [f64; 3] = std::array::from_fn(|a| target[a] - from[a]);
        let view = View::new(&self.chunks);
        let moved = self
            .collider
            .movement(&view, mover, bounds, wanted, was_on_ground, 0.0)
            .movement;
        // The height is the client of its (`handleMoveVehicle`).
        let off = squared([wanted[0] - moved[0], 0.0, wanted[2] - moved[2]]);
        let at = |shift: [f64; 3]| Bounds {
            min: std::array::from_fn(|a| bounds.min[a] + shift[a] + SKIN),
            max: std::array::from_fn(|a| bounds.max[a] + shift[a] - SKIN),
        };
        let free = !self.collider.touches(&view, Mover::default(), at([0.0; 3]));
        if free && (off > WRONG || self.collider.touches(&view, Mover::default(), at(wanted))) {
            self.send_back(id, vehicle);
            return Ok(());
        }
        let Some(boat) = self.entities.store.get_mut::<Boat>(vehicle) else {
            return Ok(());
        };
        boat.position = target;
        boat.yaw = yaw % 360.0;
        boat.on_ground = on_ground;
        Ok(())
    }

    /// Where the vehicle really is, to the client which steers it.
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
