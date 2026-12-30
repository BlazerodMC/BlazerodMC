//! What presses the pressure plates (`BasePressurePlateBlock`): players and the other entities.

use blazerod_data::Plate;
use blazerod_world::save::GameType;

use super::entities::ticks;
use super::place::BLOCKS_SOURCE;
use super::{Game, posture};
use crate::block::redstone::{MAX_SIGNAL, plate_signal};
use crate::collision::{BlockView, Bounds};

/// What a plate may feel: a box, and whether it is that of a living thing.
type Presser = (Bounds, bool);

/// How far inside its box an entity is looked for in the blocks around it.
const DEFLATE: f64 = 1.0e-5;

/// Whether `body` reaches into the part of the cell `pos` which the plate feels: a sixteenth in
/// from each side, a quarter of a block up (`TOUCH_AABB`).
fn on_plate(body: &Bounds, pos: [i32; 3]) -> bool {
    let [x, y, z] = pos.map(f64::from);
    let min = [x + 0.0625, y, z + 0.0625];
    let max = [x + 0.9375, y + 0.25, z + 0.9375];
    (0..3).all(|i| body.max[i] > min[i] && body.min[i] < max[i])
}

impl Game {
    /// Every player but the spectators, then every entity of the chunks which tick them.
    fn pressers(&self) -> Vec<Presser> {
        let players = self.players.values().filter(|playing| {
            playing.player.game_mode != GameType::Spectator && !playing.death.buried
        });
        let players = players.map(|playing| {
            let height = posture::size(playing.body.pose).0;
            (Bounds::player(playing.player.position, height), true)
        });
        let entities = self.entities.store.live().filter_map(|entry| {
            let body = entry.entity.body();
            let chunk = [0, 2].map(|i| (body.position[i].floor() as i32) >> 4);
            ticks(&self.chunks, &self.tickets, chunk).then(|| (body.bounds(), body.living()))
        });
        players.chain(entities).collect()
    }

    /// `entityInside` of the plates which are up and have something in their cell.
    pub(super) fn press_plates(&mut self) {
        let pressers = self.pressers();
        for (body, _) in &pressers {
            let from = body.min.map(|c| (c + DEFLATE).floor() as i32);
            let to = body.max.map(|c| (c - DEFLATE).floor() as i32);
            for x in from[0]..=to[0] {
                for y in from[1]..=to[1] {
                    for z in from[2]..=to[2] {
                        let state = self.chunks.block_state(x, y, z);
                        if state.and_then(plate_signal) == Some(0) {
                            self.check_plate([x, y, z], &pressers);
                        }
                    }
                }
            }
        }
    }

    /// The scheduled tick of the plate at `pos`: it looks again while it is down.
    pub(super) fn tick_plate(&mut self, pos: [i32; 3]) {
        let [x, y, z] = pos;
        let state = self.chunks.block_state(x, y, z);
        if state
            .and_then(plate_signal)
            .is_some_and(|signal| signal > 0)
        {
            let pressers = self.pressers();
            self.check_plate(pos, &pressers);
        }
    }

    /// `checkPressed`: what the plate gives now, told around it, heard, and asked again while
    /// it is down.
    fn check_plate(&mut self, pos: [i32; 3], pressers: &[Presser]) {
        let [x, y, z] = pos;
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        let (Some(old), Some(opening)) = (plate_signal(state), state.block().opening()) else {
            return;
        };
        let Some(plate) = opening.plate else {
            return;
        };
        let felt = pressers
            .iter()
            .filter(|(body, living)| (plate != Plate::Mobs || *living) && on_plate(body, pos));
        let signal = match plate {
            Plate::Everything | Plate::Mobs => u8::from(felt.take(1).count() > 0) * MAX_SIGNAL,
            Plate::Weighted(full) => {
                let count = felt.take(full.into()).count() as u32;
                (count * u32::from(MAX_SIGNAL)).div_ceil(full.into()) as u8
            }
        };
        if signal != old {
            self.chunks.write_plate(pos, state, signal);
            let sound = match (old, signal) {
                (0, _) => Some(opening.open),
                (_, 0) => Some(opening.close),
                _ => None,
            };
            if let Some(sound) = sound {
                let at = pos.map(|c| f64::from(c) + 0.5);
                self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, 1.0);
            }
        }
        if signal > 0 {
            let ticks = opening.press_ticks.unwrap_or_default().into();
            self.chunks.schedule_tick(
                pos,
                state.block(),
                ticks,
                blazerod_world::ticks::NORMAL_PRIORITY,
            );
        }
    }
}

#[cfg(test)]
mod tests;
