//! What presses the pressure plates (`BasePressurePlateBlock`): players and the other entities.

use std::collections::{HashMap, HashSet};

use blazerod_data::Plate;
use blazerod_world::save::GameType;

use super::entities::ticks;
use super::place::BLOCKS_SOURCE;
use super::{Game, posture};
use crate::block::redstone::{MAX_SIGNAL, plate_signal};
use crate::collision::{BlockView, Bounds};
use crate::entities::Entity;

/// How far inside its box an entity is looked for in the blocks around it.
const DEFLATE: f64 = 1.0e-5;

/// What lies on the plates of each cell, gathered one column of entities at a time as plates
/// ask: each entity near a plate is looked at once, however many plates there are.
#[derive(Debug, Default)]
struct Felt {
    columns: HashSet<[i32; 2]>,
    /// How many there are, and how many of them are living.
    cells: HashMap<[i32; 3], [u32; 2]>,
}

/// The plates' own state, shared by those which tick in one game tick.
#[derive(Debug, Default)]
pub(super) struct Weighing(Option<Felt>);

/// Whether `body` reaches into the part of the cell `pos` which the plate feels: a sixteenth in
/// from each side, a quarter of a block up (`TOUCH_AABB`).
fn on_plate(body: &Bounds, pos: [i32; 3]) -> bool {
    let [x, y, z] = pos.map(f64::from);
    let min = [x + 0.0625, y, z + 0.0625];
    let max = [x + 0.9375, y + 0.25, z + 0.9375];
    (0..3).all(|i| body.max[i] > min[i] && body.min[i] < max[i])
}

/// The cells `body` reaches into, its faces aside.
fn cells(body: &Bounds) -> impl Iterator<Item = [i32; 3]> + use<> {
    let from = body.min.map(|c| (c + DEFLATE).floor() as i32);
    let to = body.max.map(|c| (c - DEFLATE).floor() as i32);
    (from[0]..=to[0]).flat_map(move |x| {
        (from[1]..=to[1]).flat_map(move |y| (from[2]..=to[2]).map(move |z| [x, y, z]))
    })
}

impl Felt {
    fn add(&mut self, body: &Bounds, living: bool) {
        for cell in cells(body).filter(|&cell| on_plate(body, cell)) {
            let [all, alive] = self.cells.entry(cell).or_default();
            *all += 1;
            *alive += u32::from(living);
        }
    }
}

impl Game {
    /// Every player but the spectators.
    fn player_boxes(&self) -> impl Iterator<Item = Bounds> {
        let players = self.players.values().filter(|playing| {
            playing.player.game_mode != GameType::Spectator && !playing.death.buried
        });
        players.map(|playing| {
            let height = posture::size(playing.body.pose).0;
            Bounds::player(playing.player.position, height)
        })
    }

    /// What is known before any plate is asked about: the players, who are few.
    fn felt(&self) -> Felt {
        let mut felt = Felt::default();
        for body in self.player_boxes() {
            felt.add(&body, true);
        }
        felt
    }

    /// How many lie on the plate at `pos`, and how many of them are living. An entity counts
    /// whether its chunk ticks entities or not (`getEntitiesOfClass`).
    fn weigh(&mut self, felt: &mut Felt, pos @ [x, _, z]: [i32; 3]) -> [u32; 2] {
        let around = self.entities.store.reach();
        for column_x in (x - around) >> 4..=(x + around) >> 4 {
            for column_z in (z - around) >> 4..=(z + around) >> 4 {
                let column = [column_x, column_z];
                if !felt.columns.insert(column) {
                    continue;
                }
                for at in self.entities.store.in_chunk(column) {
                    let body = self.entities.store.entry(at).entity.body();
                    felt.add(&body.bounds(), body.living());
                    #[cfg(test)]
                    {
                        self.entities.weighed += 1;
                    }
                }
            }
        }
        felt.cells.get(&pos).copied().unwrap_or_default()
    }

    /// `entityInside` of the plates which are up and have something in their cell: a player, or
    /// an entity which ticks.
    pub(super) fn press_plates(&mut self) {
        let entities = self.entities.store.live().filter_map(|entry| {
            // A cloud presses nothing by itself: it never applies the blocks it is in
            // (`applyEffectsFromBlocks`), and only counts on a plate which another asks.
            if matches!(entry.entity, Entity::Cloud(_)) {
                return None;
            }
            let body = entry.entity.body();
            let chunk = [0, 2].map(|i| (body.position[i].floor() as i32) >> 4);
            ticks(&self.chunks, &self.tickets, chunk).then(|| body.bounds())
        });
        let mut seen = HashSet::new();
        let mut up = Vec::new();
        for body in self.player_boxes().chain(entities) {
            for cell @ [x, y, z] in cells(&body) {
                let state = self.chunks.block_state(x, y, z);
                if state.and_then(plate_signal) == Some(0) && seen.insert(cell) {
                    up.push(cell);
                }
            }
        }
        if up.is_empty() {
            return;
        }
        let mut felt = self.felt();
        for pos in up {
            self.check_plate(pos, &mut felt);
        }
    }

    /// The scheduled tick of the plate at `pos`: it looks again while it is down.
    pub(super) fn tick_plate(&mut self, pos: [i32; 3], weighing: &mut Weighing) {
        let [x, y, z] = pos;
        let state = self.chunks.block_state(x, y, z);
        if state
            .and_then(plate_signal)
            .is_some_and(|signal| signal > 0)
        {
            let felt = weighing.0.get_or_insert_with(|| self.felt());
            self.check_plate(pos, felt);
        }
    }

    /// `checkPressed`: what the plate gives now, told around it, heard, and asked again while
    /// it is down.
    fn check_plate(&mut self, pos: [i32; 3], felt: &mut Felt) {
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
        let [all, living] = self.weigh(felt, pos);
        let signal = match plate {
            Plate::Everything => u8::from(all > 0) * MAX_SIGNAL,
            Plate::Mobs => u8::from(living > 0) * MAX_SIGNAL,
            Plate::Weighted(full) => {
                let count = all.min(full.into());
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
