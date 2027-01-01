//! The other portal of a Nether portal (`NetherPortalBlock.getPortalDestination`,
//! `PortalForcer`): the one searched through the points of interest, else the one made, and
//! where who goes through stands in it.
//!
//! Everything is of the dimension in the fields, which is the one gone to.

use std::collections::BTreeSet;

use blazerod_data::{Block, BlockState};
use blazerod_world::ChunkPos;
use blazerod_world::heightmap::HeightmapType;
use blazerod_world::poi::PoiRecord;

use super::Game;
use crate::block::portal::portal;
use crate::collision::{BlockView, Bounds, block_boxes};
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE};

/// How far along each side of the target a portal is looked for: going to the Nether, and back.
pub(super) const NEAR_IN_NETHER: i32 = 16;
pub(super) const NEAR_IN_OVERWORLD: i32 = 128;
/// The columns around the target where one may be made.
const SPIRAL: i32 = 16;
/// The most a portal measures, along it and up.
const LARGEST: i32 = 21;

/// What is known of the portal entered, and of who goes through it.
#[derive(Debug, Clone, Copy)]
pub(super) struct PortalEntry {
    pub axis_x: bool,
    /// Where they stand in it (`getRelativePortalPosition`).
    pub offset: [f64; 3],
    /// Their width and height.
    pub size: [f64; 2],
    /// One who watches has no portal made for them.
    pub may_make: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PortalExit {
    pub position: [f64; 3],
    /// Added to the yaw.
    pub turn: f32,
}

/// The chunks which must be loaded before the exit can be told.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Wanted(pub Vec<ChunkPos>);

/// The inside of the portal gone to: its lowest north-western cell, its width and its height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rectangle {
    pub(super) corner: [i32; 3],
    pub(super) width: i32,
    pub(super) height: i32,
}

/// A cell `along` the axis and `up` from `from`.
fn cell([x, y, z]: [i32; 3], along_x: bool, along: i32, up: i32) -> [i32; 3] {
    match along_x {
        true => [x + along, y + up, z],
        false => [x, y + up, z + along],
    }
}

/// `BlockPos.spiralAround` from the east and then the south: the offsets, ring after ring.
fn spiral(radius: i32) -> impl Iterator<Item = [i32; 2]> {
    const LEGS: [[i32; 2]; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];
    let legs = (0..=4 * radius).flat_map(|leg| {
        let steps = leg / 2 + 1;
        std::iter::repeat_n(LEGS[(leg % 4) as usize], steps as usize)
    });
    let walk = legs.scan([0, 0], |at, [dx, dz]| {
        *at = [at[0] + dx, at[1] + dz];
        Some(*at)
    });
    // The last leg stops one step short: the square is full.
    let side = 2 * radius as usize + 1;
    std::iter::once([0, 0]).chain(walk).take(side * side)
}

/// `getMaxRectangleLocation`: the largest rectangle under these columns, as the first and last
/// of them and its height.
fn under(columns: &[i32]) -> (usize, usize, i32) {
    let (mut start, mut end, mut height) = (0, 0, 0);
    let mut open = vec![0];
    for column in 1..=columns.len() {
        let here = columns.get(column).copied().unwrap_or(0);
        while let Some(&top) = open.last() {
            let tall = columns[top];
            if here >= tall {
                open.push(column);
                break;
            }
            open.pop();
            let from = open.last().map_or(0, |&below| below + 1);
            if tall * (column - from) as i32 > height * (end - start) as i32 {
                (start, end, height) = (from, column, tall);
            }
        }
        if open.is_empty() {
            open.push(column);
        }
    }
    (start, end, height)
}

/// `BlockUtil.getLargestRectangleAround` of the cells like that at `center`.
pub(super) fn rectangle(
    like: impl Fn([i32; 3]) -> bool,
    center: [i32; 3],
    along_x: bool,
) -> Rectangle {
    // How far from `from` the cells go on, by steps of `along` and `up`.
    let reach = |from: [i32; 3], along: i32, up: i32, limit: i32| {
        let next = |steps: i32| cell(from, along_x, along * steps, up * steps);
        (1..=limit).take_while(|&steps| like(next(steps))).count() as i32
    };
    let [back, ahead] = [-1, 1].map(|side| reach(center, side, 0, LARGEST));
    // For each column, how far down and up it goes: never further than the one before it.
    let mut columns = vec![[0, 0]; (back + ahead + 1) as usize];
    let middle = back as usize;
    columns[middle] = [-1, 1].map(|side| reach(center, 0, side, LARGEST));
    for (side, count) in [(-1, back), (1, ahead)] {
        let mut last = columns[middle];
        for step in 1..=count {
            let from = cell(center, along_x, side * step, 0);
            last = [reach(from, 0, -1, last[0]), reach(from, 0, 1, last[1])];
            columns[(back + side * step) as usize] = last;
        }
    }
    let below = columns[middle][0];
    let (mut best, mut low) = ((0, 0, 0, 0), 0);
    for row in (0..=below).rev() {
        let heights: Vec<i32> = columns
            .iter()
            .map(|&[down, up]| {
                let (first, last) = (below - down, below + up);
                if row >= first && row <= last {
                    last + 1 - row
                } else {
                    0
                }
            })
            .collect();
        let (start, end, height) = under(&heights);
        let width = (end - start) as i32;
        if width * height > best.1 * best.2 {
            best = (start as i32, width, height, 0);
            low = row;
        }
    }
    let (start, width, height, _) = best;
    Rectangle {
        corner: cell(center, along_x, start - back, low - below),
        width,
        height,
    }
}

/// The chunks of the columns up to `reach` blocks from `x` and `z`.
fn chunks_around([x, _, z]: [i32; 3], reach: i32) -> impl Iterator<Item = ChunkPos> {
    let (low, high) = (
        [(x - reach) >> 4, (z - reach) >> 4],
        [(x + reach) >> 4, (z + reach) >> 4],
    );
    (low[1]..=high[1]).flat_map(move |z| (low[0]..=high[0]).map(move |x| ChunkPos { x, z }))
}

/// Whether `state` is a portal, and along x.
fn axis_of(state: BlockState) -> Option<bool> {
    (state.block() == Block::NETHER_PORTAL).then(|| state == portal(true))
}

impl Game {
    /// Where one who enters a portal comes out in this dimension, `target` being where they
    /// were, already scaled and within the border. `stored` are the portals recorded in chunks
    /// which are not loaded, as far as 16 blocks from the target in the Nether and 128 outside.
    /// `None`: there is no portal and no room for one, and nobody moves.
    pub(super) fn portal_exit(
        &mut self,
        target: [i32; 3],
        to_nether: bool,
        entry: &PortalEntry,
        stored: &[([i32; 3], PoiRecord)],
    ) -> Result<Option<PortalExit>, Wanted> {
        let exit = self.exit_portal(target, to_nether, entry, stored)?;
        Ok(exit.map(|exit| self.place_in(exit, entry)))
    }

    /// The portal one comes out of, found or made.
    pub(super) fn exit_portal(
        &mut self,
        target: [i32; 3],
        to_nether: bool,
        entry: &PortalEntry,
        stored: &[([i32; 3], PoiRecord)],
    ) -> Result<Option<Rectangle>, Wanted> {
        let found = self.closest_portal(target, to_nether, stored)?;
        let exit = match found {
            Some(at) => {
                let Some(state) = self.portal_cell(at) else {
                    return Ok(None);
                };
                let along_x = axis_of(state) == Some(true);
                let like = |pos| self.portal_cell(pos) == Some(state);
                rectangle(like, at, along_x)
            }
            None => {
                self.loaded(chunks_around(target, SPIRAL + 4))?;
                let made = entry
                    .may_make
                    .then(|| self.make_portal(target, entry.axis_x));
                match made.flatten() {
                    Some(made) => made,
                    None => return Ok(None),
                }
            }
        };
        Ok(Some(exit))
    }

    fn portal_cell(&self, [x, y, z]: [i32; 3]) -> Option<BlockState> {
        self.chunks.block_state(x, y, z)
    }

    fn loaded(&self, chunks: impl Iterator<Item = ChunkPos>) -> Result<(), Wanted> {
        let missing: BTreeSet<(i32, i32)> = chunks
            .filter(|&pos| self.chunks.get(pos).is_none())
            .map(|pos| (pos.z, pos.x))
            .collect();
        match missing.is_empty() {
            true => Ok(()),
            false => Err(Wanted(
                missing
                    .into_iter()
                    .map(|(z, x)| ChunkPos { x, z })
                    .collect(),
            )),
        }
    }

    /// `findClosestPortalPosition`: the nearest record of a portal which is still one, the
    /// lowest of those as near.
    fn closest_portal(
        &self,
        target: [i32; 3],
        to_nether: bool,
        stored: &[([i32; 3], PoiRecord)],
    ) -> Result<Option<[i32; 3]>, Wanted> {
        let near = if to_nether {
            NEAR_IN_NETHER
        } else {
            NEAR_IN_OVERWORLD
        };
        let within = |at: [i32; 3]| {
            (at[0] - target[0]).abs() <= near
                && (at[2] - target[2]).abs() <= near
                && self.border.holds_block(at[0], at[2])
        };
        let mut found: Vec<[i32; 3]> = self
            .chunks
            .points_in_square(target, near)
            // A chunk in memory answers for itself: it is newer than its file.
            .chain(stored.iter().copied().filter(|&(at, _)| {
                let pos = ChunkPos {
                    x: at[0] >> 4,
                    z: at[2] >> 4,
                };
                self.chunks.get(pos).is_none()
            }))
            .filter(|(at, record)| record.kind.name == "minecraft:nether_portal" && within(*at))
            .map(|(at, _)| at)
            .collect();
        found.sort_by_key(|&at| {
            let away = [0, 1, 2].map(|a| (i64::from(at[a]) - i64::from(target[a])).pow(2));
            (away.iter().sum::<i64>(), at[1], at[2] >> 4, at[0] >> 4)
        });
        for at in found {
            // The portal around it may reach into the chunks beside.
            self.loaded(chunks_around(at, LARGEST + 1))?;
            if self.portal_cell(at).and_then(axis_of).is_some() {
                return Ok(Some(at));
            }
        }
        Ok(None)
    }

    /// `createPortal`: on the nearest ground with room for a frame and for one to step out of
    /// it, else on the nearest with room for the frame alone, else on a platform in the air.
    fn make_portal(&mut self, origin: [i32; 3], along_x: bool) -> Option<Rectangle> {
        let heights = self.chunks.heights(origin)?;
        let (min, mut highest) = (*heights.start(), *heights.end());
        // `logicalHeight`: the Nether's roof is not built on.
        if self.dimension == 1 {
            highest = highest.min(min + 127);
        }
        let (ahead, side) = match along_x {
            true => ([1, 0], [0, 1]),
            false => ([0, 1], [-1, 0]),
        };
        let away = |[x, y, z]: [i32; 3]| {
            let off = [x - origin[0], y - origin[1], z - origin[2]];
            off.iter().map(|&by| i64::from(by).pow(2)).sum::<i64>()
        };
        let (mut full, mut partial): (Option<[i32; 3]>, Option<[i32; 3]>) = (None, None);
        for [dx, dz] in spiral(SPIRAL) {
            let [x, z] = [origin[0] + dx, origin[2] + dz];
            let next = [x + ahead[0], z + ahead[1]];
            if !self.border.holds_block(x, z) || !self.border.holds_block(next[0], next[1]) {
                continue;
            }
            let mut y = highest.min(self.first_free(x, z));
            while y >= min {
                if self.open_for_portal([x, y, z]) {
                    let top = y;
                    while y > min && self.open_for_portal([x, y - 1, z]) {
                        y -= 1;
                    }
                    let room = top - y;
                    let at = [x, y, z];
                    if y + 4 <= highest
                        && (room <= 0 || room >= 3)
                        && self.hosts_frame(at, ahead, side, 0)
                    {
                        let better =
                            |best: Option<[i32; 3]>| best.is_none_or(|best| away(best) > away(at));
                        if self.hosts_frame(at, ahead, side, -1)
                            && self.hosts_frame(at, ahead, side, 1)
                            && better(full)
                        {
                            full = Some(at);
                        }
                        if full.is_none() && better(partial) {
                            partial = Some(at);
                        }
                    }
                }
                y -= 1;
            }
        }
        let obsidian = Block::OBSIDIAN.default_state();
        let pos = match full.or(partial) {
            Some(pos) => pos,
            None => {
                let low = (min + 1).max(70);
                let high = highest - 9;
                if high < low {
                    return None;
                }
                let [west, north, east, south] = self.border.edges();
                let within = |at: i32, low: f64, high: f64| {
                    f64::from(at)
                        .clamp(low, high - f64::from(1.0e-5_f32))
                        .floor() as i32
                };
                let pos = [
                    within(origin[0] - ahead[0], west, east),
                    origin[1].clamp(low, high),
                    within(origin[2] - ahead[1], north, south),
                ];
                for across in -1..2 {
                    for along in 0..2 {
                        for up in -1..3 {
                            let state = match up < 0 {
                                true => obsidian,
                                false => Block::AIR.default_state(),
                            };
                            let at = [
                                pos[0] + along * ahead[0] + across * side[0],
                                pos[1] + up,
                                pos[2] + along * ahead[1] + across * side[1],
                            ];
                            self.chunks.change_block(at, state, UPDATE_ALL);
                        }
                    }
                }
                pos
            }
        };
        for along in -1..3 {
            for up in -1..4 {
                if along == -1 || along == 2 || up == -1 || up == 3 {
                    let at = cell(pos, along_x, along, up);
                    self.chunks.change_block(at, obsidian, UPDATE_ALL);
                }
            }
        }
        let inside = portal(along_x);
        for along in 0..2 {
            for up in 0..3 {
                let at = cell(pos, along_x, along, up);
                self.chunks
                    .change_block(at, inside, UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE);
            }
        }
        Some(Rectangle {
            corner: pos,
            width: 2,
            height: 3,
        })
    }

    /// The `MOTION_BLOCKING` height of the column: the first block above what stops a body.
    fn first_free(&self, x: i32, z: i32) -> i32 {
        let pos = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        self.chunks.get(pos).map_or(i32::MIN, |loaded| {
            let heights = loaded.chunk.heightmap(HeightmapType::MotionBlocking);
            let free = heights.get((x & 15) as usize, (z & 15) as usize);
            loaded.chunk.min_y() + free as i32
        })
    }

    /// `canPortalReplaceBlock`.
    fn open_for_portal(&self, pos: [i32; 3]) -> bool {
        self.portal_cell(pos)
            .is_some_and(|state| state.replaceable() && state.fluid_amount() == 0)
    }

    /// `canHostFrame`, `across` cells beside the plane of the frame: ground under it and room
    /// above.
    fn hosts_frame(&self, pos: [i32; 3], ahead: [i32; 2], side: [i32; 2], across: i32) -> bool {
        (-1..3).all(|along| {
            (-1..4).all(|up| {
                let at = [
                    pos[0] + ahead[0] * along + side[0] * across,
                    pos[1] + up,
                    pos[2] + ahead[1] * along + side[1] * across,
                ];
                match up < 0 {
                    true => self.portal_cell(at).is_some_and(BlockState::legacy_solid),
                    false => self.open_for_portal(at),
                }
            })
        })
    }

    /// `createDimensionTransition`: the same place in the portal as in the one entered, turned
    /// with it, and clear of the blocks.
    pub(super) fn place_in(&self, exit: Rectangle, entry: &PortalEntry) -> PortalExit {
        let along_x = self.portal_cell(exit.corner).and_then(axis_of) != Some(false);
        let [width, height] = entry.size;
        let right = width / 2.0 + (f64::from(exit.width) - width) * entry.offset[0];
        let up = (f64::from(exit.height) - height) * entry.offset[1];
        let forward = 0.5 + entry.offset[2];
        let [x, y, z] = exit.corner.map(f64::from);
        let position = match along_x {
            true => [x + right, y + up, z + forward],
            false => [x + forward, y + up, z + right],
        };
        PortalExit {
            position: self.clear_of_blocks(position, entry.size),
            turn: if entry.axis_x == along_x { 0.0 } else { 90.0 },
        }
    }

    /// `findCollisionFreePosition`: the nearest place, up to a block higher, where the body does
    /// not stand in a block.
    fn clear_of_blocks(&self, bottom: [f64; 3], [width, height]: [f64; 2]) -> [f64; 3] {
        if width > 4.0 || height > 4.0 {
            return bottom;
        }
        let center = [bottom[0], bottom[1] + height / 2.0, bottom[2]];
        let half = [width / 2.0, height / 2.0, width / 2.0];
        // Where the middle of the body may be.
        let margin = 1.0e-6;
        let allowed = Bounds {
            min: [
                center[0] - half[0] - margin,
                center[1] - margin,
                center[2] - half[2] - margin,
            ],
            max: [
                center[0] + half[0] + margin,
                center[1] + 1.0 + margin,
                center[2] + half[2] + margin,
            ],
        };
        let size = [width, height, width];
        let searched = Bounds {
            min: [0, 1, 2].map(|a| allowed.min[a] - size[a]),
            max: [0, 1, 2].map(|a| allowed.max[a] + size[a]),
        };
        let mut free = vec![allowed];
        for solid in block_boxes(&self.chunks, searched) {
            if !self
                .border
                .holds_box([solid.min[0], solid.min[2]], [solid.max[0], solid.max[2]])
            {
                continue;
            }
            let taken = Bounds {
                min: [0, 1, 2].map(|a| solid.min[a] - half[a]),
                max: [0, 1, 2].map(|a| solid.max[a] + half[a]),
            };
            free = free.iter().flat_map(|&part| without(part, taken)).collect();
        }
        let away = |at: [f64; 3]| (0..3).map(|a| (at[a] - center[a]).powi(2)).sum::<f64>();
        let closest = free
            .iter()
            .map(|part| [0, 1, 2].map(|a| center[a].clamp(part.min[a], part.max[a])))
            .min_by(|&a, &b| away(a).total_cmp(&away(b)));
        closest.map_or(bottom, |at| [at[0], at[1] - height / 2.0, at[2]])
    }
}

/// The parts of `from` outside `taken`.
fn without(from: Bounds, taken: Bounds) -> Vec<Bounds> {
    // Thinner than the shapes of vanilla tell apart.
    const THIN: f64 = 1.0e-7;
    let overlaps =
        (0..3).all(|a| from.min[a] < taken.max[a] - THIN && from.max[a] > taken.min[a] + THIN);
    if !overlaps {
        return vec![from];
    }
    let mut parts = Vec::new();
    let mut rest = from;
    for a in 0..3 {
        if rest.min[a] < taken.min[a] - THIN {
            let mut part = rest;
            part.max[a] = taken.min[a];
            parts.push(part);
            rest.min[a] = taken.min[a];
        }
        if rest.max[a] > taken.max[a] + THIN {
            let mut part = rest;
            part.min[a] = taken.max[a];
            parts.push(part);
            rest.max[a] = taken.max[a];
        }
    }
    parts
}

#[cfg(test)]
mod tests;
