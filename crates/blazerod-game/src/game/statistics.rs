//! What the game counts of a player (`ServerPlayer.awardStat`), and tells them when they ask.

use std::sync::Arc;

use blazerod_data::CustomStat;
use blazerod_protocol::play::clientbound::{AwardStats, StatCount};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::{List, VarInt};

use super::Playing;
use crate::entity_data::SHIFT;
use crate::stats::Stat;

impl Playing {
    /// Counts `by` more of `stat`.
    pub(super) fn count(&mut self, stat: CustomStat, by: i32) {
        Arc::make_mut(&mut self.player.statistics).add(Stat::custom(stat), by);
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

#[cfg(test)]
mod tests;
