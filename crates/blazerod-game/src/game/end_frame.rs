//! An eye of ender put in the frame of an End portal (`EnderEyeItem.useOn`), and the portal of
//! the ring which it completes (`EndPortalFrameBlock.getOrCreatePortalShape`).

use blazerod_data::{Block, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::LevelEvent;

use super::place::Click;
use super::{Game, encoded};
use crate::block::Direction;
use crate::collision::BlockView;
use crate::fluid::left_by;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

/// The level events: an eye going in its frame, and a portal which opens.
const FILLED: i32 = 1503;
const OPENED: i32 = 1038;
/// The side of the ring, corners included.
const SIDE: i32 = 5;
/// How far from a player of its dimension a sound heard by all is put.
const HEARD_FROM: f64 = 32.0;

/// Where `steps` from `origin` along `direction` lead.
fn along(origin: [i32; 3], direction: Direction, steps: i32) -> [i32; 3] {
    let one = direction.from([0; 3]);
    [0, 1, 2].map(|axis| origin[axis] + one[axis] * steps)
}

/// The way vanilla's pattern runs along a row, from those to its front and to its top.
fn right(forwards: Direction, up: Direction) -> Direction {
    let ([a, b, c], [x, y, z]) = (forwards.from([0; 3]), up.from([0; 3]));
    let cross = [b * z - c * y, c * x - a * z, a * y - b * x];
    let all = Direction::ALL.into_iter();
    all.clone()
        .find(|side| side.from([0; 3]) == cross)
        .unwrap_or(forwards)
}

/// The side a frame with its eye must face, at `column` and `row` of the pattern. `None` for the
/// corners and the middle, which may be anything.
fn asked(column: i32, row: i32) -> Option<&'static str> {
    let (first, last) = (0, SIDE - 1);
    let inner = |at| at > first && at < last;
    match (column, row) {
        (column, 0) if inner(column) => Some("north"),
        (column, row) if inner(column) && row == last => Some("south"),
        (0, row) if inner(row) => Some("west"),
        (column, row) if column == last && inner(row) => Some("east"),
        _ => None,
    }
}

/// The frame of that side, with its eye.
fn is_frame(view: &impl BlockView, [x, y, z]: [i32; 3], facing: &str) -> bool {
    view.block_state(x, y, z).is_some_and(|state| {
        state.block() == Block::END_PORTAL_FRAME
            && state.with_property("eye", "true") == Some(state)
            && state.with_property("facing", facing) == Some(state)
    })
}

/// The lowest corner of the inside of the portal of a ring through `from`, as
/// `BlockPattern.find` searches for it: every way to lay the pattern, from every cell up to four
/// further along each axis. Only a ring whose frames all face inward is found.
fn ring(view: &impl BlockView, from: [i32; 3]) -> Option<[i32; 3]> {
    let [x, y, z] = from;
    let origins = (0..SIDE).flat_map(move |dz| {
        (0..SIDE).flat_map(move |dy| (0..SIDE).map(move |dx| [x + dx, y + dy, z + dz]))
    });
    for origin in origins {
        for forwards in Direction::ALL {
            for up in Direction::ALL {
                if up == forwards || up == forwards.opposite() {
                    continue;
                }
                let across = right(forwards, up);
                let found = (0..SIDE * SIDE).all(|at| {
                    let (column, row) = (at % SIDE, at / SIDE);
                    asked(column, row).is_none_or(|facing| {
                        let cell = along(along(origin, up, -row), across, column);
                        is_frame(view, cell, facing)
                    })
                });
                if found {
                    let [x, y, z] = origin;
                    return Some([x - 3, y, z - 3]);
                }
            }
        }
    }
    None
}

impl Game {
    /// Puts the eye of `slot` in the clicked frame, which has none.
    pub(super) fn put_eye(&mut self, id: i32, click: Click, slot: usize) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let at = [x, y, z];
        let state = self.chunks.block_state(x, y, z);
        let filled = state
            .filter(|state| state.block() == Block::END_PORTAL_FRAME)
            .and_then(|state| {
                let filled = state.set(properties::EYE, true)?;
                (filled != state).then_some(filled)
            });
        let Some(filled) = filled else {
            return false;
        };
        self.chunks.change_block(at, filled, UPDATE_CLIENTS);
        self.chunks.output_changed(at, Block::END_PORTAL_FRAME);
        self.use_up(id, slot);
        self.level_event(FILLED, at, 0);
        if let Some([x, y, z]) = ring(&self.chunks, at) {
            for (dx, dz) in (0..3).flat_map(|dx| (0..3).map(move |dz| (dx, dz))) {
                let cell = [x + dx, y, z + dz];
                // `destroyBlock`: what stood inside drops.
                let there = self.chunks.block_state(cell[0], cell[1], cell[2]);
                if let Some(there) = there.filter(|state| !state.air()) {
                    self.chunks.destroy(cell, there);
                    self.chunks.change_block(cell, left_by(there), UPDATE_ALL);
                }
                let portal = Block::END_PORTAL.default_state();
                self.chunks.change_block(cell, portal, UPDATE_CLIENTS);
            }
            self.heard_by_all(OPENED, [x + 1, y, z + 1]);
        }
        self.swing_arm(id, click.offhand);
        true
    }

    /// `globalLevelEvent`: every player hears it, from its side, unless the game rule keeps it to
    /// those near. Those of another dimension hear it where they stand.
    pub(super) fn heard_by_all(&mut self, event: i32, at: [i32; 3]) {
        if !self.game_rules.values.global_sound_events {
            return self.level_event(event, at, 0);
        }
        let centre = at.map(|c| f64::from(c) + 0.5);
        let heard = |position: [f64; 3]| {
            let away = [0, 1, 2].map(|axis| centre[axis] - position[axis]);
            let length = away.iter().map(|step| step * step).sum::<f64>().sqrt();
            if length < HEARD_FROM {
                centre
            } else {
                [0, 1, 2].map(|axis| position[axis] + away[axis] / length * HEARD_FROM)
            }
        };
        let packet = |position: [f64; 3]| {
            let [x, y, z] = position.map(|c| c.floor() as i32);
            encoded(&Clientbound::LevelEvent(LevelEvent {
                event,
                position: BlockPos { x, y, z },
                data: 0,
                global: true,
            }))
        };
        for playing in self.players.values_mut() {
            if let Ok(out) = packet(heard(playing.player.position)) {
                playing.out.push(out);
            }
        }
        for dimension in self.other_levels() {
            self.in_level(dimension, |there| {
                for playing in there.players.values_mut() {
                    if let Ok(out) = packet(playing.player.position) {
                        playing.out.push(out);
                    }
                }
            });
        }
    }
}

#[cfg(test)]
mod tests;
