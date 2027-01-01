//! The night skipped by the sleepers (`ServerLevel.tick`, `updateSleepingPlayerList`,
//! `SleepStatus`), which moves the overworld clock and ends the rain.

use blazerod_text::Text;
use blazerod_world::save::GameType;

use super::clock::OVERWORLD_CLOCK;
use super::{Game, system_overlay};

const WAKE_UP: &str = "minecraft:wake_up_from_sleep";

#[derive(Debug)]
pub(super) struct Night {
    /// The `players_sleeping_percentage` game rule.
    percentage: i32,
    /// `SleepStatus`: the players who are not spectators, and the sleepers among them.
    pub(super) active: i32,
    pub(super) sleeping: i32,
}

impl Night {
    /// Exchanges who counts for the night of a dimension ([`Game::swap_level`]).
    pub(super) fn swap_level(&mut self, sleepers: &mut [i32; 2]) {
        let Self {
            active,
            sleeping,
            percentage: _,
        } = self;
        std::mem::swap(active, &mut sleepers[0]);
        std::mem::swap(sleeping, &mut sleepers[1]);
    }
}

impl Default for Night {
    fn default() -> Self {
        Self {
            percentage: 100,
            active: 0,
            sleeping: 0,
        }
    }
}

impl Night {
    /// `sleepersNeeded`.
    fn needed(&self) -> i32 {
        let share = self.active.wrapping_mul(self.percentage) as f32 / 100.0;
        (share.ceil() as i32).max(1)
    }

    /// `canSleepThroughNights`.
    pub(super) fn possible(&self) -> bool {
        self.percentage <= 100
    }
}

impl Game {
    pub fn set_night_rules(&mut self, percentage: i32, advance_time: bool) {
        self.night.percentage = percentage;
        self.clocks.advance_time = advance_time;
    }

    /// Counts the sleepers, and skips the night once enough have slept long enough.
    pub(super) fn tick_night(&mut self) {
        self.count_sleepers();
        let needed = self.night.needed();
        let deep = self.players.values().filter(|playing| {
            playing.player.sleeping.is_some() && playing.player.sleep_timer >= 100
        });
        if self.night.sleeping < needed || (deep.count() as i64) < needed.into() {
            return;
        }
        if self.clocks.advance_time {
            self.move_to_marker(OVERWORLD_CLOCK, WAKE_UP);
        }
        // `wakeUpAllPlayers`: nothing is told of it.
        self.night.sleeping = 0;
        for id in self.ids() {
            let asleep = self.players.get(&id);
            if asleep.is_some_and(|playing| playing.player.sleeping.is_some()) {
                self.wake(id, false);
            }
        }
        if self.weather.advance && self.is_raining() {
            self.reset_weather_cycle();
        }
    }

    /// `updateSleepingPlayerList` and `announceSleepStatus`, once per tick.
    fn count_sleepers(&mut self) {
        // Vanilla takes a dead body out of the level, and out of the count with it.
        let there = self.players.values().filter(|p| !p.death.buried);
        let playing = there.map(|playing| &playing.player);
        let (mut active, mut sleeping) = (0, 0);
        for player in playing.filter(|player| player.game_mode != GameType::Spectator) {
            active += 1;
            sleeping += i32::from(player.sleeping.is_some());
        }
        let night = &mut self.night;
        let changed = (night.sleeping > 0 || sleeping > 0)
            && (night.active, night.sleeping) != (active, sleeping);
        (night.active, night.sleeping) = (active, sleeping);
        if !changed || !night.possible() {
            return;
        }
        let needed = night.needed();
        let message = if sleeping >= needed {
            Text::translatable("sleep.skipping_night")
        } else {
            Text::translatable("sleep.players_sleeping")
                .arg(sleeping)
                .arg(needed)
        };
        if let Ok(message) = system_overlay(&message) {
            self.broadcast_level(&message);
        }
    }
}

#[cfg(test)]
mod tests;
