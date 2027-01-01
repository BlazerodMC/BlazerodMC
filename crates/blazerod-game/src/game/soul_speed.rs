//! Soul Speed: the boots which go quicker over soul sand and soul soil, wear for it, and raise
//! souls and their sound behind (`soul_speed.json`). The modifiers are the server's; the client,
//! told of them, moves by them.

use std::sync::LazyLock;

use blazerod_data::{Block, ParticleType, SoundEvent, synced};
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::eating::PLAYERS_SOURCE;
use crate::body::cell;
use crate::collision::BlockView;

/// `#soul_speed_blocks`, looked up once.
static SOUL_BLOCKS: LazyLock<&'static [u16]> = LazyLock::new(|| {
    let blocks = synced::TAGS
        .iter()
        .filter(|one| one.registry == Block::REGISTRY.name);
    let found = blocks
        .flat_map(|one| one.tags)
        .find(|tag| tag.0 == "minecraft:soul_speed_blocks");
    found.map_or(&[], |tag| tag.1)
});
/// The `Inventory` slot of the boots.
const FEET: usize = 36;
/// The chance of one point of damage to the boots, for each level.
const WEARS: f32 = 0.04;
/// The ticks between two souls, the chance of their sound, and how fast one goes at least.
const EVERY: u32 = 5;
const HEARD: f32 = 0.35;
const MOVES: f64 = 9.999_999_747_378_752e-6;

/// What of a player the boots were last judged by.
#[derive(Debug, Clone, Default)]
pub(super) struct Soul {
    cell: [i32; 3],
    grounded: bool,
    level: Option<i32>,
}

impl Game {
    pub(super) fn tick_soul_speed(&mut self) {
        for id in self.ids() {
            self.soul_speed_of(id);
        }
    }

    fn soul_speed_of(&mut self, id: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let player = &playing.player;
        let spectator = player.game_mode == blazerod_world::save::GameType::Spectator;
        let level = player.soul_speed_level().filter(|_| !spectator);
        let was = playing.soul.clone();
        // Nothing worn and nothing to take off: no block is read.
        if level.is_none() && was.level.is_none() {
            return;
        }
        let at = player.position;
        let (here, grounded) = (cell(at), player.on_ground);
        let below = playing.on_block(0.500_001, at);
        let on_soul = self
            .chunks
            .block_state(below[0], below[1], below[2])
            .is_some_and(|state| SOUL_BLOCKS.contains(&state.block().id()));
        let flying = player.abilities.flying || playing.gliding();
        let riding = playing.riding().is_some();
        let moved = playing.known_movement;
        let width = f64::from(playing.size().width);
        // `onChangedBlock`: another cell, a fall which ends, other boots.
        let changed = here != was.cell || grounded && !was.grounded || level != was.level;
        if changed {
            // Asked of the player: a respawn takes the modifiers off.
            let lasts = player.quickened() && !grounded;
            let active = level.is_some() && !riding && !flying && (on_soul || lasts);
            if let Some(playing) = self.players.get_mut(&id) {
                let health = playing.player.health;
                if playing.player.set_soul_speed(level.filter(|_| active)) {
                    playing.show_attributes(health);
                }
            }
        }
        if let Some(playing) = self.players.get_mut(&id) {
            playing.soul = Soul {
                cell: here,
                grounded,
                level,
            };
        }
        let Some(level) = level else {
            return;
        };
        // `random_chance` is the first term of the wear and of the sound: each is drawn whether
        // the rest holds or not.
        if changed {
            let wears = self.entities.random.next_float() < WEARS * level as f32;
            if wears && grounded && on_soul {
                self.damage_item(id, FEET, 1);
            }
        }
        let heard = self.entities.random.next_float() < HEARD;
        let runs = moved[0].hypot(moved[2]) >= MOVES;
        if !self.tick_count.is_multiple_of(EVERY) || !(grounded && on_soul && runs && !flying) {
            return;
        }
        let random = &mut self.entities.random;
        let [x, z] = [0, 2].map(|a| at[a] + (random.next_double() - 0.5) * width);
        let speed = [-0.2 * moved[0] as f32, 0.1, -0.2 * moved[2] as f32];
        let pitch = 0.6 + random.next_float() * 0.4;
        self.send_particles(ParticleType::SOUL, [x, at[1] + 0.1, z], speed, 1.0, 0);
        if heard {
            let sound = i32::from(SoundEvent::PARTICLE_SOUL_ESCAPE.id());
            self.play_sound(None, at, sound, PLAYERS_SOURCE, 0.6, pitch);
        }
    }
}

#[cfg(test)]
mod tests;
