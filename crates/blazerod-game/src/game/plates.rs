//! What presses the pressure plates (`BasePressurePlateBlock`): players and the other entities.

use std::collections::{HashMap, HashSet};

use blazerod_data::{Block, EntityType, Plate, properties};
use blazerod_world::save::GameType;
use blazerod_world::ticks::NORMAL_PRIORITY;

use super::Game;
use super::entities::ticks;
use super::place::BLOCKS_SOURCE;
use crate::block::redstone::{MAX_SIGNAL, plate_signal};
use crate::collision::{BlockView, Bounds};
use crate::entities::Entity;
use crate::world_change::UPDATE_ALL;

/// How loud a hook clicks.
const HOOK_VOLUME: f32 = 0.4;
/// The game ticks between two looks of a pressed string.
const STRING_RECHECK: i32 = 10;

/// How far inside its box an entity is looked for in the blocks around it.
const DEFLATE: f64 = 1.0e-5;

/// What lies on the plates of each cell, gathered one column of entities at a time as plates
/// ask: each entity near a plate is looked at once, however many plates there are.
#[derive(Debug, Default)]
struct Felt {
    columns: HashSet<[i32; 2]>,
    /// One entry for each cell reached: a farm of creatures pays one look for each of its
    /// cells, whatever is in it.
    cells: HashMap<[i32; 3], Reached>,
}

/// What reaches into a cell.
#[derive(Clone, Copy, Debug, Default)]
struct Reached {
    /// How many lie on its plate, and how many of them are living.
    all: u32,
    living: u32,
    /// Whether its string is reached, lying on the floor and strung.
    loose: bool,
    strung: bool,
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

/// Whether `body`, which reaches into the cell `pos`, is in its string: half a block from the
/// floor, or the thin line of a string which is strung (`SHAPE_ATTACHED`).
fn in_string(body: &Bounds, pos: [i32; 3], strung: bool) -> bool {
    let [low, high] = if strung {
        [1.0 / 16.0, 2.5 / 16.0]
    } else {
        [0.0, 0.5]
    };
    let floor = f64::from(pos[1]);
    body.max[1] > floor + low && body.min[1] < floor + high
}

/// The cells `body` reaches into, its faces aside.
pub(super) fn cells(body: &Bounds) -> impl Iterator<Item = [i32; 3]> + use<> {
    let from = body.min.map(|c| (c + DEFLATE).floor() as i32);
    let to = body.max.map(|c| (c - DEFLATE).floor() as i32);
    (from[0]..=to[0]).flat_map(move |x| {
        (from[1]..=to[1]).flat_map(move |y| (from[2]..=to[2]).map(move |z| [x, y, z]))
    })
}

/// `isIgnoringBlockTriggers`, of those held here: neither counted on a plate nor in a string.
fn ignores_triggers(entity: &Entity) -> bool {
    match entity {
        Entity::ArmorStand(stand) => stand.marker,
        Entity::Mob(mob) => mob.species.kind == EntityType::BAT,
        Entity::OminousItem(_) => true,
        _ => false,
    }
}

impl Felt {
    fn add(&mut self, body: &Bounds, living: bool) {
        for cell in cells(body) {
            let plate = on_plate(body, cell);
            let loose = in_string(body, cell, false);
            let strung = in_string(body, cell, true);
            if !(plate || loose || strung) {
                continue;
            }
            let there = self.cells.entry(cell).or_default();
            there.all += u32::from(plate);
            there.living += u32::from(plate && living);
            there.loose |= loose;
            there.strung |= strung;
        }
    }
}

impl Game {
    /// Every player but the spectators.
    fn player_boxes(&self) -> impl Iterator<Item = Bounds> {
        let players = self.players.values().filter(|playing| {
            playing.player.game_mode != GameType::Spectator && !playing.death.buried
        });
        players.map(|playing| playing.size().bounds(playing.player.position))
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
                    let entity = &self.entities.store.entry(at).entity;
                    if !ignores_triggers(entity) {
                        let body = entity.body();
                        // A stand is a `LivingEntity`, though it does not step as one.
                        let living = body.living() || matches!(entity, Entity::ArmorStand(_));
                        // What hangs is thinner than its body says.
                        match entity {
                            Entity::Frame(frame) => felt.add(&frame.shape(), living),
                            _ => felt.add(&body.bounds(), living),
                        }
                    }
                    #[cfg(test)]
                    {
                        self.entities.weighed += 1;
                    }
                }
            }
        }
        let there = felt.cells.get(&pos).copied().unwrap_or_default();
        [there.all, there.living]
    }

    /// The clicks of the hooks.
    pub(super) fn send_hook_sounds(&mut self) {
        for (pos, sound, pitch) in std::mem::take(&mut self.chunks.hook_sounds) {
            let at = pos.map(|c| f64::from(c) + 0.5);
            self.play_sound(None, at, sound, BLOCKS_SOURCE, HOOK_VOLUME, pitch);
        }
    }

    /// `checkPressed` of the string at `pos`: the hooks are told as something comes into it or
    /// leaves, and it looks again while something is there.
    fn check_string(&mut self, pos @ [x, y, z]: [i32; 3], felt: &mut Felt) {
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        let was = state.get(properties::POWERED) == Some(true);
        self.weigh(felt, pos);
        let strung = state.get(properties::ATTACHED) == Some(true);
        let there = felt.cells.get(&pos).copied().unwrap_or_default();
        let pressed = if strung { there.strung } else { there.loose };
        if pressed != was
            && let Some(new) = state.set(properties::POWERED, pressed)
        {
            self.chunks.change_block(pos, new, UPDATE_ALL);
            self.chunks.string_changes(pos, new);
        }
        if pressed || was {
            let ticks = if pressed { STRING_RECHECK } else { 1 };
            self.chunks
                .schedule_tick(pos, Block::TRIPWIRE, ticks, NORMAL_PRIORITY);
        }
    }

    /// The scheduled tick of the string at `pos`: it looks again while it is pressed.
    pub(super) fn tick_string(&mut self, pos @ [x, y, z]: [i32; 3], weighing: &mut Weighing) {
        let state = self.chunks.block_state(x, y, z);
        let pressed = state.is_some_and(|state| {
            state.block() == Block::TRIPWIRE && state.get(properties::POWERED) == Some(true)
        });
        if pressed {
            let felt = weighing.0.get_or_insert_with(|| self.felt());
            self.check_string(pos, felt);
        }
    }

    /// `entityInside` of the plates which are up and have something in their cell: a player, or
    /// an entity which ticks. Of the strings too, and of the hoppers an item is in.
    pub(super) fn press_plates(&mut self) {
        let entities = self.entities.store.live().filter_map(|entry| {
            // A cloud presses nothing by itself: it never applies the blocks it is in
            // (`applyEffectsFromBlocks`), and only counts on a plate which another asks.
            // Nor does a frame, which never moves.
            if matches!(entry.entity, Entity::Cloud(_) | Entity::Frame(_)) {
                return None;
            }
            let body = entry.entity.body();
            let chunk = [0, 2].map(|i| (body.position[i].floor() as i32) >> 4);
            let item = match &entry.entity {
                Entity::Item(item) => Some(item.id),
                _ => None,
            };
            ticks(&self.chunks, &self.tickets, chunk).then(|| (body.bounds(), item))
        });
        let mut seen = HashSet::new();
        let mut up = Vec::new();
        let mut strings = Vec::new();
        let mut hoppers = Vec::new();
        let players = self.player_boxes().map(|body| (body, None));
        for (body, item) in players.chain(entities) {
            for cell @ [x, y, z] in cells(&body) {
                let Some(state) = self.chunks.block_state(x, y, z) else {
                    continue;
                };
                if let Some(item) = item
                    && state.block() == Block::HOPPER
                {
                    hoppers.push((cell, item));
                }
                if plate_signal(state) == Some(0) && seen.insert(cell) {
                    up.push(cell);
                }
                // A string which is pressed looks again by itself.
                let strung = state.get(properties::ATTACHED) == Some(true);
                if state.block() == Block::TRIPWIRE
                    && state.get(properties::POWERED) == Some(false)
                    && in_string(&body, cell, strung)
                    && !self.chunks.awaits_tick(cell, Block::TRIPWIRE)
                    && seen.insert(cell)
                {
                    strings.push(cell);
                }
            }
        }
        for (pos, item) in hoppers {
            self.item_in_hopper(pos, item);
        }
        if up.is_empty() && strings.is_empty() {
            return;
        }
        let mut felt = self.felt();
        for pos in up {
            self.check_plate(pos, &mut felt);
        }
        for pos in strings {
            self.check_string(pos, &mut felt);
        }
        self.send_hook_sounds();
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
            self.chunks
                .schedule_tick(pos, state.block(), ticks, NORMAL_PRIORITY);
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod string_tests;
