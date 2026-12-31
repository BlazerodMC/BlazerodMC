//! The kicks the game decides from one tick to the next: `player-idle-timeout` and, without
//! `allow-flight`, prolonged flight (`ServerGamePacketListenerImpl.tick` and `tickPlayer`).
//!
//! A player floats when their last accepted movement did not go down, they were standing on
//! nothing, and no block surrounds their box or the space just below. Neither creative nor
//! spectator players float, nor one who rides: what counts for them is
//! whether the vehicle they steer does. Levitation, trident and sleeping are not
//! simulated yet.

use std::time::{Duration, Instant};

use blazerod_data::Block;
use blazerod_world::save::GameType;

use super::movement::{Terrain, View, cell};
use super::{Game, Playing};
use crate::collision::BlockView;

/// `getMaximumFlyingTicks` at a player's gravity.
const FLYING_TICKS: u32 = 80;
/// The same at a boat's gravity, half a player's.
const VEHICLE_FLYING_TICKS: u32 = 160;
/// The square of the smallest step that counts as an action (`handlePlayerKnownMovement`).
const STILL: f64 = 1.0e-5_f32 as f64;
pub(super) const IDLING: &str = "multiplayer.disconnect.idling";
pub(super) const FLYING: &str = "multiplayer.disconnect.flying";
/// `Connection.PACKET_HANDLER_ERROR_DISCONNECT_REASON`.
pub(super) const PACKET_ERROR: &str = "disconnect.packetError";

/// The packets that nothing else reads yet and that reset the timeout: their content is not
/// examined.
const ALWAYS: [&str; 2] = [
    "minecraft:client_command",
    "minecraft:container_button_click",
];
/// And only once the client is loaded.
const ONCE_LOADED: [&str; 1] = ["minecraft:spectator_action"];

/// Whether the unread packet `name` matters to the game.
#[must_use]
pub fn is_action(name: &str) -> bool {
    ALWAYS.contains(&name) || ONCE_LOADED.contains(&name)
}

/// What is kept about a player in order to kick them.
#[derive(Debug)]
pub(super) struct Watch {
    pub last_action: Instant,
    floating: bool,
    floating_ticks: u32,
    /// The vehicle they steer was last left in the air, and for how many ticks.
    pub vehicle_floating: bool,
    vehicle_floating_ticks: u32,
    /// A packet has arrived since the last tick.
    pub heard: bool,
}

impl Watch {
    pub(super) fn new() -> Self {
        Self {
            last_action: Instant::now(),
            floating: false,
            floating_ticks: 0,
            vehicle_floating: false,
            vehicle_floating_ticks: 0,
            heard: false,
        }
    }
}

/// `noBlocksAround`: only air in the box inflated by a sixteenth and extended 0.55 downward. A
/// missing chunk is not air: vanilla would have loaded it.
pub(super) fn only_air(view: &View, min: [f64; 3], max: [f64; 3]) -> bool {
    let mut low = min.map(|c| c - 0.0625);
    low[1] += -0.55;
    let [low, high] = [cell(low), cell(max.map(|c| c + 0.0625))];
    let air = |x, y, z| {
        view.block_state(x, y, z).is_some_and(|state| {
            matches!(
                state.block(),
                Block::AIR | Block::CAVE_AIR | Block::VOID_AIR
            )
        })
    };
    (low[0]..=high[0]).all(|x| (low[1]..=high[1]).all(|y| (low[2]..=high[2]).all(|z| air(x, y, z))))
}

impl Playing {
    pub(super) fn acted(&mut self) {
        self.watch.last_action = Instant::now();
    }

    /// An unread packet, with the vanilla conditions that we know how to judge.
    pub(super) fn unread(&mut self, name: &str) {
        let spectator = self.player.game_mode == GameType::Spectator;
        let counts = match name {
            "minecraft:spectator_action" => spectator,
            _ => true,
        };
        if counts && (ALWAYS.contains(&name) || self.client_loaded() && ONCE_LOADED.contains(&name))
        {
            self.acted();
        }
    }

    /// After an accepted movement of `moved`, the box at its new place. `stood`: the server saw the
    /// player on the ground before this movement.
    pub(super) fn judge_move(&mut self, terrain: &Terrain, moved: [f64; 3], stood: bool) {
        if moved.iter().map(|c| c * c).sum::<f64>() > STILL {
            self.acted();
        }
        let bounds = self.bounds();
        self.watch.floating = moved[1] >= -0.03125
            && !stood
            && self.player.game_mode != GameType::Spectator
            && !self.player.abilities.may_fly
            // Nor on wings, nor in the spin of Riptide, which carries them up.
            && !self.gliding()
            && self.spin.is_none()
            && only_air(&View::new(terrain.chunks), bounds.min, bounds.max);
    }

    /// The reason to kick the player on this tick, if there is one.
    ///
    /// Vanilla kicks for flying even a client that no longer says anything; here the kick waits to
    /// hear from the player, so that a network outage in the middle of a jump does not kick.
    fn verdict(&mut self, allow_flight: bool, idle: Option<Duration>) -> Option<&'static str> {
        if self.predictions.broken {
            return Some(PACKET_ERROR);
        }
        let watch = &mut self.watch;
        let heard = std::mem::take(&mut watch.heard);
        let flies = watch.floating && !allow_flight && self.vehicle.is_none();
        if flies && self.player.health > 0.0 {
            watch.floating_ticks = watch.floating_ticks.saturating_add(1);
            if heard && watch.floating_ticks > FLYING_TICKS {
                log::warn!("{} was kicked for floating too long!", self.name);
                return Some(FLYING);
            }
        } else {
            watch.floating = false;
            watch.floating_ticks = 0;
        }
        // `clientVehicleIsFloating`.
        if watch.vehicle_floating && !allow_flight && self.vehicle.is_some() {
            watch.vehicle_floating_ticks = watch.vehicle_floating_ticks.saturating_add(1);
            if heard && watch.vehicle_floating_ticks > VEHICLE_FLYING_TICKS {
                log::warn!("{} was kicked for floating a vehicle too long!", self.name);
                return Some(FLYING);
            }
        } else {
            watch.vehicle_floating = false;
            watch.vehicle_floating_ticks = 0;
        }
        idle.filter(|&limit| watch.last_action.elapsed() > limit)
            .map(|_| IDLING)
    }
}

impl Game {
    pub(super) fn judge_players(&mut self) {
        let allow_flight = self.rules.allow_flight;
        let minutes = u64::try_from(self.rules.player_idle_timeout).unwrap_or(0);
        let idle = (minutes > 0).then(|| Duration::from_secs(minutes * 60));
        for (&id, playing) in &mut self.players {
            playing.command_spam = playing.command_spam.saturating_sub(1);
            playing.chat_spam = playing.chat_spam.saturating_sub(1);
            playing.drop_spam = playing.drop_spam.saturating_sub(1);
            if let Some(reason) = playing.verdict(allow_flight, idle) {
                self.expelled.push((id, reason));
            }
        }
    }

    /// The players to kick since the last call, with the message key.
    pub fn take_expelled(&mut self) -> Vec<(i32, &'static str)> {
        std::mem::take(&mut self.expelled)
    }
}

#[cfg(test)]
mod tests;
