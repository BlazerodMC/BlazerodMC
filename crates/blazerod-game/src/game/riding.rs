//! Who sits in what (`Entity.startRiding`, `stopRiding`): a player in a seat of a boat.
//! [`Playing::riding`] is the one place which says it.

use blazerod_data::{CustomStat, Fluid};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::SetPassengers;
use blazerod_protocol::{List, VarInt};
use blazerod_world::save::GameType;
use blazerod_worldgen::mth::{cos, sin};

use super::movement::View;
use super::{Game, Out, Playing, encoded};
use crate::boat::{Boat, has_chest};
use crate::collision::{BlockView, Bounds, Mover};
use crate::entity_data::SHIFT;

/// `getMaxPassengers`.
const SEATS: usize = 2;
/// `Avatar.DEFAULT_VEHICLE_ATTACHMENT`: how far over their feet a player sits.
const SITS: f64 = 0.6;
/// How far beyond the reach an entity is used.
const BEYOND: f64 = 3.0;
/// `getDismountPoses`: standing, crouching, swimming.
const HEIGHTS: [f64; 3] = [1.8, 1.5, 0.6];
/// The width of a player.
const WIDE: f64 = 0.6;

pub(super) fn passengers(boat: &Boat) -> Clientbound<'static> {
    Clientbound::SetPassengers(SetPassengers {
        vehicle: VarInt(boat.id),
        passengers: List(boat.riders.iter().map(|&id| VarInt(id)).collect()),
    })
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
        if let Some(boat) = self.entities.store.get_mut::<Boat>(vehicle) {
            boat.riders.retain(|&rider| rider != id);
            boat.riders_changed = true;
            playing.out.extend(encoded(&passengers(boat)).ok());
            // Nobody left to pull the oars.
            if boat.riders.is_empty() && boat.paddles != [false; 2] {
                boat.paddles = [false; 2];
                boat.dirty = true;
            }
        }
    }

    /// Where a rider is saved: on top of what they sit in, as their seat may be in the ground.
    /// Vanilla saves the vehicle with them, which is not done yet.
    pub(super) fn ashore(&self, id: i32) -> Option<[f64; 3]> {
        let boat = self.boats().get(self.players.get(&id)?.riding()?)?;
        let [x, _, z] = boat.position;
        Some([x, boat.body.bounds().max[1], z])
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
        let full = under || boat.riders.len() >= seats || playing.riding() == Some(target);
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
            let boat = self.boats().get(vehicle);
            let boat = boat.filter(|boat| !boat.removed && !boat.swamped());
            match boat {
                Some(boat) if !off => {
                    let at = seat(boat, id);
                    if let Some(playing) = self.players.get_mut(&id) {
                        // `checkRidingStatistics`.
                        let from = playing.player.position;
                        let moved: f64 = (0..3).map(|a| (at[a] - from[a]).powi(2)).sum();
                        playing.count_scaled(CustomStat::BOAT_ONE_CM, moved.sqrt(), 100.0);
                        // The chunks around them, and who sees them, follow.
                        playing.body.moved |= playing.player.position != at;
                        playing.player.position = at;
                        playing.player.fall_distance = 0.0;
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

    fn water_at(&self, at: [f64; 3]) -> bool {
        let [x, y, z] = at.map(|c| c.floor() as i32);
        let state = self.chunks.block_state(x, y, z);
        state.is_some_and(|state| state.fluid() == Fluid::WATER)
    }

    /// Who sits in the vehicle of `id`, for one who has just been shown that player.
    pub(super) fn passengers_of_the_vehicle(&self, id: i32) -> Option<Out> {
        let vehicle = self.players.get(&id)?.riding()?;
        let boat = self.boats().get(vehicle)?;
        encoded(&passengers(boat)).ok()
    }
}

mod steering;

#[cfg(test)]
mod afloat;
#[cfg(test)]
mod cargo;
#[cfg(test)]
mod tests;
