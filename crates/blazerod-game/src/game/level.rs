//! What a game holds of one dimension (`ServerLevel`), apart from what it holds for the server
//! (`MinecraftServer`). The dimension being run is in the fields of [`Game`] under their own
//! names, the others are kept beside it as [`Level`]s and swapped in for their turn.

#![cfg_attr(
    not(test),
    expect(dead_code, reason = "used once a second dimension can be loaded, #590")
)]

use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::mem::swap;

use blazerod_worldgen::random::LegacyRandom;

use crate::chunk_tickets::ChunkTickets;
use crate::loaded_chunks::LoadedChunks;
use crate::tracker::Tracker;

use super::{Game, beacons, block_events, border, entities, spawning, treasure};

/// What one dimension has of its own.
#[derive(Debug)]
pub(super) struct Level {
    pub(super) chunks: LoadedChunks,
    pub(super) tickets: ChunkTickets,
    pub(super) entities: entities::Entities,
    pub(super) block_events: block_events::BlockEvents,
    pub(super) tracker: Tracker,
    pub(super) spawning: spawning::Spawning,
    pub(super) border: border::WorldBorder,
    pub(super) noise_sea_level: Option<i32>,
    pub(super) hunts: treasure::Hunts,
    /// What the beacons have measured, by their position.
    pub(super) beacons: HashMap<[i32; 3], beacons::Beacon>,
    /// `Level.randValue`, which draws the positions of random ticks.
    pub(super) random_position: i32,
    /// `Level.random`.
    pub(super) random: LegacyRandom,
    /// The levels of rain and of thunder.
    pub(super) weather: [f32; 2],
    /// `SleepStatus`: the players who count for the night, and the sleepers among them.
    pub(super) sleepers: [i32; 2],
}

impl Game {
    /// A dimension with nothing in it yet, under the settings of this game.
    pub(super) fn new_level(&self) -> Level {
        let mut chunks = LoadedChunks::default();
        chunks.max_chained = self.chunks.max_chained;
        chunks.tnt_inert = self.chunks.tnt_inert;
        // The game rules are the server's; what else the fluids follow is the dimension's.
        let (here, fluids) = (&self.chunks.fluid_rules, &mut chunks.fluid_rules);
        fluids.water_sources = here.water_sources;
        fluids.lava_sources = here.lava_sources;
        chunks.time = self.time;
        chunks.set_tick_time(self.time);
        // Any seed will do: vanilla's is not fixed.
        let seed = RandomState::new().hash_one(0);
        chunks.shape_random = Some(LegacyRandom::new(seed as i64));
        Level {
            chunks,
            tickets: ChunkTickets::new(self.rules.view_distance, self.rules.simulation_distance),
            entities: entities::Entities::default(),
            block_events: block_events::BlockEvents::default(),
            tracker: Tracker::default(),
            spawning: spawning::Spawning::default(),
            border: border::WorldBorder::new(self.rules.max_world_size),
            noise_sea_level: None,
            hunts: treasure::Hunts::default(),
            beacons: HashMap::new(),
            random_position: (seed >> 32) as i32,
            random: LegacyRandom::new(seed as i64),
            weather: [0.0; 2],
            sleepers: [0; 2],
        }
    }

    /// Exchanges the dimension in the fields of this game with `level`, without copying
    /// anything.
    ///
    /// A new field of [`Game`] does not compile until it is named here. It belongs to a
    /// dimension if vanilla keeps it in `ServerLevel`, `Level` or what these own: swap it,
    /// and add it to [`Level`]. It is global if vanilla keeps it in `MinecraftServer`,
    /// `PlayerList` or a static, or if it is a setting of the whole server: bind it to `_`.
    /// A struct of which only a part belongs to a dimension has its own `swap_level`.
    pub(super) fn swap_level(&mut self, level: &mut Level) {
        let Game {
            // Of the dimension.
            chunks,
            tickets,
            entities,
            block_events,
            tracker,
            spawning,
            border,
            noise_sea_level,
            hunts,
            beacons,
            // In part of the dimension.
            loot,
            random_ticks,
            weather,
            night,
            // Global.
            maps: _,
            trees: _,
            fire_spread_radius: _,
            natural_regeneration: _,
            damage_rules: _,
            movement_check: _,
            commands: _,
            locating: _,
            stop_requested: _,
            rules: _,
            players: _,
            natural_strikes: _,
            listed: _,
            collider: _,
            load: _,
            queue: _,
            turn: _,
            time: _,
            clocks: _,
            scoreboard: _,
            game_rules: _,
            tick_count: _,
            latency_ticks: _,
            last_entity_id: _,
            expelled: _,
            dismissed: _,
            saves_asked: _,
            saving_off: _,
            default_mode_set: _,
            world_spawn_moved: _,
            access: _,
        } = self;
        swap(chunks, &mut level.chunks);
        swap(tickets, &mut level.tickets);
        swap(entities, &mut level.entities);
        swap(block_events, &mut level.block_events);
        swap(tracker, &mut level.tracker);
        swap(spawning, &mut level.spawning);
        swap(border, &mut level.border);
        swap(noise_sea_level, &mut level.noise_sea_level);
        swap(hunts, &mut level.hunts);
        swap(beacons, &mut level.beacons);
        loot.swap_level(&mut level.random);
        random_ticks.swap_level(&mut level.random_position);
        weather.swap_level(&mut level.weather);
        night.swap_level(&mut level.sleepers);
    }
}

#[cfg(test)]
mod tests;
