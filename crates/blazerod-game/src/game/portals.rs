//! A player who stands in a Nether portal and goes through it (`Entity.handlePortal`,
//! `PortalProcessor`, `NetherPortalBlock.getPortalDestination`).
//!
//! The chunks of the other side are read and loaded while the player waits in the portal: no
//! tick waits for them, and walking out gives the crossing up. Nothing of the waiting is saved:
//! a server which stops in the middle finds the player in their portal, who starts again.

use blazerod_data::{Block, TicketType};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{LevelEvent, Relatives};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::level::coordinate_scale;
use super::portal_exit::{NEAR_IN_NETHER, NEAR_IN_OVERWORLD, PortalEntry, Wanted, rectangle};
use super::travel::Travel;
use super::{Game, LEVELS, Playing};
use crate::block::portal::portal;
use crate::collision::BlockView;
use crate::loaded_chunks::poi::Found;

const NETHER: usize = 1;
const OVERWORLD: usize = 0;
/// `Player.getDimensionChangingDelay`.
const COOLDOWN: i32 = 10;
/// How much of the time spent in a portal a tick outside takes back.
const DECAY: i32 = 4;
/// The radius of the ticket at the portal gone to (`PortalForcer.TICKET_RADIUS`).
const EXIT_RADIUS: u8 = 3;
/// The level event of the sound of a journey, heard by who made it.
const TRAVEL_SOUND: i32 = 1032;
/// `ROTATION` and `DELTA`: the yaw is turned by, and the motion is the player's own.
const KEPT: u16 = 0b1111_1000;

/// How far a player is on their way through a portal.
#[derive(Debug, Default)]
pub(super) struct InPortal {
    /// The ticks spent in it (`PortalProcessor.portalTime`).
    time: i32,
    pending: Option<Crossing>,
}

/// A crossing which waits for the other side.
#[derive(Debug)]
struct Crossing {
    to: usize,
    target: [i32; 3],
    entry: PortalEntry,
    /// The search of the recorded portals, until `records` has its answer.
    request: u64,
    records: Option<Vec<Found>>,
}

/// The chunk of a block.
fn chunk([x, _, z]: [i32; 3]) -> ChunkPos {
    ChunkPos {
        x: x >> 4,
        z: z >> 4,
    }
}

impl Game {
    /// A tick of the portals, for the players of the dimension in the fields.
    pub(super) fn tick_portals(&mut self) {
        let ids: Vec<i32> = self.players.keys().copied().collect();
        for id in ids {
            self.tick_portal(id);
        }
    }

    fn tick_portal(&mut self, id: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let alive = playing.player.health > 0.0;
        // Who rides goes with what they ride, which does not travel yet.
        let found = (alive && playing.riding().is_none())
            .then(|| self.portal_around(playing))
            .flatten();
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let cooling = playing.player.portal_cooldown > 0;
        if cooling {
            playing.player.portal_cooldown -= 1;
        }
        let Some(at) = found else {
            let inside = &mut playing.portal;
            inside.time = (inside.time - DECAY).max(0);
            if let Some(crossing) = inside.pending.take() {
                self.forget_portals(crossing.request);
            }
            return;
        };
        if cooling {
            // It does not run out while they stay.
            playing.player.portal_cooldown = COOLDOWN;
            return;
        }
        if let Some(crossing) = playing.portal.pending.take() {
            self.go_on(id, crossing);
            return;
        }
        let rules = &self.game_rules.values;
        let delay = match playing.player.abilities.invulnerable {
            true => rules.players_nether_portal_creative_delay,
            false => rules.players_nether_portal_default_delay,
        };
        let waited = playing.portal.time;
        playing.portal.time = waited.saturating_add(1);
        if waited >= delay {
            self.set_off(id, at);
        }
    }

    /// The first cell of portal which the body of `playing` is in.
    fn portal_around(&self, playing: &Playing) -> Option<[i32; 3]> {
        let bounds = playing.bounds();
        // `checkInsideBlocks`: the box a little smaller.
        let low = bounds.min.map(|c| (c + 1.0e-5).floor() as i32);
        let high = bounds.max.map(|c| (c - 1.0e-5).floor() as i32);
        (low[0]..=high[0])
            .flat_map(|x| (low[1]..=high[1]).map(move |y| (x, y)))
            .flat_map(|(x, y)| (low[2]..=high[2]).map(move |z| [x, y, z]))
            .find(|&[x, y, z]| {
                let state = self.chunks.block_state(x, y, z);
                state.is_some_and(|state| state.block() == Block::NETHER_PORTAL)
            })
    }

    /// Puts off the next crossing until the player leaves this portal.
    fn stay(&mut self, id: i32) {
        if let Some(playing) = self.players.get_mut(&id) {
            playing.player.portal_cooldown = COOLDOWN;
            playing.portal = InPortal::default();
        }
    }

    /// The time is up: what is wanted of the other side is asked for.
    fn set_off(&mut self, id: i32, at: [i32; 3]) {
        let from = self.dimension;
        let to = if from == NETHER { OVERWORLD } else { NETHER };
        // `isAllowedToEnterPortal`, and a Nether which the server does not open: the portal
        // shimmers and does nothing, once for each time one steps in.
        let barred = to == NETHER && !self.game_rules.values.allow_entering_nether_using_portals;
        if barred || self.reach_rank(LEVELS[to]).is_none() {
            return self.stay(id);
        }
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let position = playing.player.position;
        let scale = coordinate_scale(from) / coordinate_scale(to);
        let bounds = playing.bounds();
        let size = [bounds.max[0] - bounds.min[0], bounds.max[1] - bounds.min[1]];
        let may_make = playing.player.game_mode != GameType::Spectator;
        let [x, y, z] = at;
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        let along_x = state == portal(true);
        let like = |[x, y, z]: [i32; 3]| self.chunks.block_state(x, y, z) == Some(state);
        let around = rectangle(like, at, along_x);
        // `getRelativePosition`, forward being nothing for the living.
        let along = if along_x { 0 } else { 2 };
        let share = |axis: usize, least: f64, room: f64, middle: f64| {
            if room > 0.0 {
                ((position[axis] - least) / room).clamp(0.0, 1.0)
            } else {
                middle
            }
        };
        let right = share(
            along,
            f64::from(around.corner[along]) + size[0] / 2.0,
            f64::from(around.width) - size[0],
            0.5,
        );
        let up = share(
            1,
            f64::from(around.corner[1]),
            f64::from(around.height) - size[1],
            0.0,
        );
        let entry = PortalEntry {
            axis_x: along_x,
            offset: [right, up, 0.0],
            size,
            may_make,
        };
        let near = if to == NETHER {
            NEAR_IN_NETHER
        } else {
            NEAR_IN_OVERWORLD
        };
        // The target, within the border of where one goes.
        let asked = self.in_level(to, |there| {
            let [west, north, east, south] = there.border.edges();
            let within = |at: f64, low: f64, high: f64| {
                at.clamp(low, high - f64::from(1.0e-5_f32)).floor() as i32
            };
            let target = [
                within(position[0] * scale, west, east),
                position[1].floor() as i32,
                within(position[2] * scale, north, south),
            ];
            // It keeps the dimension open while the records are read.
            there
                .tickets
                .add_with_radius(TicketType::PORTAL, chunk(target), 0);
            (target, there.ask_portals(target, near))
        });
        let Some((target, request)) = asked else {
            return;
        };
        if let Some(playing) = self.players.get_mut(&id) {
            playing.portal.pending = Some(Crossing {
                to,
                target,
                entry,
                request,
                records: None,
            });
        }
    }

    /// A tick of a crossing which waits: it ends in a journey, or asks for more chunks.
    fn go_on(&mut self, id: i32, mut crossing: Crossing) {
        if crossing.records.is_none() {
            crossing.records = self.portals_found(crossing.request);
        }
        let Crossing {
            to,
            target,
            entry,
            ref records,
            ..
        } = crossing;
        let answer = self.in_level(to, |there| {
            there
                .tickets
                .add_with_radius(TicketType::PORTAL, chunk(target), 0);
            let records = records.as_ref()?;
            let exit = there.portal_exit(target, to == NETHER, &entry, records);
            match &exit {
                Err(Wanted(chunks)) => {
                    for &pos in chunks {
                        there.tickets.add_with_radius(TicketType::PORTAL, pos, 0);
                    }
                }
                Ok(Some(exit)) => {
                    let at = exit.position.map(|c| c.floor() as i32);
                    let tickets = &mut there.tickets;
                    tickets.add_with_radius(TicketType::PORTAL, chunk(at), EXIT_RADIUS);
                }
                Ok(None) => {}
            }
            exit.ok()
        });
        match answer.flatten() {
            // Not read or not loaded yet.
            None => {
                if let Some(playing) = self.players.get_mut(&id) {
                    playing.portal.pending = Some(crossing);
                }
            }
            // No portal and no room for one.
            Some(None) => self.stay(id),
            Some(Some(exit)) => {
                let Some(playing) = self.players.get(&id) else {
                    return;
                };
                let (yaw, pitch) = (playing.player.yaw, playing.player.pitch);
                self.stay(id);
                self.travels.push(Travel {
                    id,
                    to,
                    place: Some((exit.position, [yaw + exit.turn, pitch])),
                    portal: Some(exit.turn),
                });
            }
        }
    }
}

impl Playing {
    /// What follows `ServerPlayer.teleport` for a journey through a portal, turned by `turn`:
    /// the client keeps its motion, and hears it.
    pub(super) fn arrive_by_portal(&mut self, turn: f32) {
        let position = self.player.position;
        self.teleport_relatively(position, [turn, 0.0], Relatives(KEPT));
        self.send(&Clientbound::LevelEvent(LevelEvent {
            event: TRAVEL_SOUND,
            position: BlockPos { x: 0, y: 0, z: 0 },
            data: 0,
            global: false,
        }));
    }
}

#[cfg(test)]
mod tests;
