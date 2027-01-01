//! What the game counts of a player (`ServerPlayer.awardStat`), and tells them when they ask.

use std::sync::Arc;

use blazerod_data::{CustomStat, EntityType, StatType};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{AwardStats, StatCount};
use blazerod_protocol::{List, VarInt};

use super::{Game, Playing};
use crate::entity_data::SHIFT;
use crate::stats::Stat;

impl Playing {
    /// Counts `by` more of `stat`.
    pub(super) fn count(&mut self, stat: CustomStat, by: i32) {
        Arc::make_mut(&mut self.player.statistics).add(Stat::custom(stat), by);
    }

    /// Counts `amount` of distance in the hundredths which the statistic holds.
    pub(super) fn count_scaled(&mut self, stat: CustomStat, amount: f64, unit: f64) {
        // `Math.round`; a count of nothing is not entered.
        let scaled = (amount * unit + 0.5).floor();
        if scaled > 0.0 {
            self.count(stat, scaled as i32);
        }
    }

    /// Counts `amount` of damage in tenths, rounded as a `float` is (`Math.round`).
    pub(super) fn count_damage(&mut self, stat: CustomStat, amount: f32) {
        let tenths = (amount * 10.0 + 0.5).floor();
        if tenths > 0.0 {
            self.count(stat, tenths as i32);
        }
    }

    /// Counts `by` more of the type `kind` for the entry `id`.
    pub(super) fn count_entry(&mut self, kind: StatType, id: u16, by: i32) {
        Arc::make_mut(&mut self.player.statistics).add(Stat::of(kind, id), by);
    }

    /// Starts `stat` over.
    pub(super) fn count_anew(&mut self, stat: CustomStat) {
        Arc::make_mut(&mut self.player.statistics).reset(Stat::custom(stat));
    }

    /// The times which pass at each tick (`ServerPlayer.doTick`).
    pub(super) fn count_time(&mut self) {
        self.count(CustomStat::PLAY_TIME, 1);
        self.count(CustomStat::TOTAL_WORLD_TIME, 1);
        if self.player.health > 0.0 {
            self.count(CustomStat::TIME_SINCE_DEATH, 1);
        }
        if self.body.data.flag(SHIFT) {
            self.count(CustomStat::SNEAK_TIME, 1);
        }
        if self.player.sleeping.is_none() {
            self.count(CustomStat::TIME_SINCE_REST, 1);
        }
    }

    /// Sends what changed since the last time (`ServerStatsCounter.sendStats`), even if nothing.
    pub(super) fn send_statistics(&mut self) {
        let changed = Arc::make_mut(&mut self.player.statistics).take_changed();
        let id = |id: u16| VarInt(i32::from(id));
        let stats = changed.into_iter().map(|(stat, count)| StatCount {
            kind: id(stat.kind),
            value: id(stat.value),
            count: VarInt(count),
        });
        let packet = AwardStats {
            stats: List(stats.collect()),
        };
        self.send(&Clientbound::AwardStats(packet));
    }
}

impl Game {
    /// The kill of a creature of `kind` by the player `id` (`Player.killedEntity`,
    /// `ServerPlayer.awardKillScore`).
    pub(super) fn count_slain(&mut self, id: i32, kind: EntityType) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.count_entry(StatType::KILLED, kind.id(), 1);
        playing.count(CustomStat::MOB_KILLS, 1);
    }

    /// What the death of the player `id` counts (`ServerPlayer.die`): `killer` is the player
    /// who is credited with it, else the creature which last hurt them.
    pub(super) fn count_own_death(&mut self, id: i32, killer: Option<i32>) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let by = killer.filter(|by| self.players.contains_key(by));
        // A creature which has died since is forgotten (`LivingEntity.baseTick`).
        let mob = playing.damage.slayer.filter(|&(mob, ..)| {
            let found = self.mobs().get(mob);
            found.is_some_and(|mob| !mob.dead())
        });
        let mob = mob.map(|(_, kind, _)| kind);
        let kind = by.map(|_| EntityType::PLAYER).or(mob);
        // Only the score of the one who kills a player: `killedEntity` is not told.
        if let Some(by) = by.filter(|&by| by != id)
            && let Some(them) = self.players.get_mut(&by)
        {
            them.count(CustomStat::PLAYER_KILLS, 1);
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if let Some(kind) = kind {
            playing.count_entry(StatType::KILLED_BY, kind.id(), 1);
        }
        playing.count(CustomStat::DEATHS, 1);
        playing.count_anew(CustomStat::TIME_SINCE_DEATH);
        playing.count_anew(CustomStat::TIME_SINCE_REST);
    }
}

#[cfg(test)]
mod tests;
