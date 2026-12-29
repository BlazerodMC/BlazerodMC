//! The engine, with the result of vanilla's `BlockLightEngine`: the level of a block is the largest
//! of its emission and, for each of its neighbors, that neighbor's level minus the block's own
//! dampening (at least 1), if the touching faces let light through.
//!
//! Light spreads from the strongest level to the weakest, with one queue of positions per level: a
//! block receives right away the highest level that can reach it.

use std::collections::VecDeque;

use std::mem;

use blazerod_data::BlockState;

use super::{SectionLight, area::LightArea, occlusion::faces_block, sky};
use crate::ChunkPos;

/// Position of a block: `x`, `y`, `z`.
pub(super) type Pos = [i32; 3];

/// The steps to the six neighbors, ordered like the directions of [`faces_block`].
pub(super) const STEPS: [Pos; 6] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
];
/// The rank of the upward step in [`STEPS`].
pub(super) const UP: usize = 3;

pub(super) fn step([x, y, z]: Pos, [dx, dy, dz]: Pos) -> Pos {
    [x + dx, y + dy, z + dz]
}

/// The working memory of a computation, to be kept from one call to the next: one per region or per
/// thread. Each call finishes its work and returns the sections to send, by loaded chunk and rank
/// in [`super::ChunkLight`], sorted by `z`, `x` then rank.
#[derive(Debug, Default)]
pub struct LightEngine {
    /// Per level, the blocks to spread: they already have this level, or must receive it (source,
    /// or block that gets it from a neighbor).
    queues: [Vec<Pos>; 16],
    /// The sky sources of an arriving chunk, at level 15, and the directions (one bit per rank of
    /// [`STEPS`]) in which they light.
    pub(super) opened: Vec<(Pos, u8)>,
    /// The blocks turned off by a change, with the level they had.
    pub(super) dark: VecDeque<(Pos, u8)>,
    /// The changed blocks, which ask their six neighbors for light again.
    pub(super) holes: Vec<Pos>,
    /// The edges of the turned-off area: a turned-off block and the direction of a neighbor that
    /// stayed lit.
    pub(super) borders: Vec<(Pos, u8)>,
    /// The states of a section in which to look for sources.
    states: Vec<u16>,
    changed: Vec<(ChunkPos, usize)>,
}

impl LightEngine {
    /// First step for chunks arriving without light (`initializeLight`): the sections to keep are
    /// created, in them and in their neighbors. What the window's layer held for them is forgotten.
    ///
    /// Each chunk then goes through [`Self::light`], after its eight neighbors have gone through
    /// this step. Until then the window says it is not lit ([`LightArea::lit`]): it receives the
    /// light of the neighbors being lit.
    pub fn initialize(
        &mut self,
        area: &mut LightArea,
        chunks: &[ChunkPos],
    ) -> &[(ChunkPos, usize)] {
        for pos in chunks {
            area.check_window(pos.x, pos.z);
            if let Some(cell) = area.cell(pos.x, pos.z) {
                area.reset(cell);
            }
        }
        area.set_lit(chunks, false);
        for pos in chunks {
            area.create(pos.x, pos.z, 0..area.sections);
        }
        self.finish(area)
    }

    /// Second step (`lightChunk`): the sources of the chunks turn on and spread, in them and in the
    /// arrived neighbors, lit or not. The light of the neighbors that [`LightArea::pull_from`]
    /// designates also enters them.
    pub fn light(&mut self, area: &mut LightArea, chunks: &[ChunkPos]) -> &[(ChunkPos, usize)] {
        for pos in chunks {
            area.check_window(pos.x, pos.z);
        }
        area.set_lit(chunks, true);
        if area.is_sky() {
            self.light_from::<true>(area, chunks);
        } else {
            self.light_from::<false>(area, chunks);
        }
        self.finish(area)
    }

    fn light_from<const SKY: bool>(&mut self, area: &mut LightArea, chunks: &[ChunkPos]) {
        for &pos in chunks {
            if !SKY {
                self.sources(area, pos);
            } else if let Some(cell) = area.cell(pos.x, pos.z) {
                self.open_sky(area, cell);
            }
        }
        // After all the sources: the edges are compared with them.
        for &pos in chunks {
            self.pull::<SKY>(area, pos);
        }
        self.spread::<SKY>(area);
    }

    /// Chunks read back with their saved light (`isLightOn`): it is kept without computation. The
    /// sections to keep are created, in them and in their neighbors.
    pub fn load(&mut self, area: &mut LightArea, chunks: &[ChunkPos]) -> &[(ChunkPos, usize)] {
        for pos in chunks {
            area.check_window(pos.x, pos.z);
        }
        // As on arrival, nothing is assumed to be 15 in them before the end.
        area.set_lit(chunks, false);
        for (i, pos) in chunks.iter().enumerate() {
            if let Some(cell) = area.cell(pos.x, pos.z) {
                area.restore(cell, &chunks[i + 1..]);
            }
        }
        for pos in chunks {
            area.create(pos.x, pos.z, 0..area.sections);
        }
        for pos in chunks {
            if let Some(cell) = area.cell(pos.x, pos.z) {
                area.adopt(cell);
            }
        }
        area.set_lit(chunks, true);
        self.finish(area)
    }

    pub(super) fn finish(&mut self, area: &mut LightArea) -> &[(ChunkPos, usize)] {
        self.changed.clear();
        area.take_touched(&mut self.changed);
        &self.changed
    }

    pub(super) fn queue(&mut self, level: u8, pos: Pos) {
        self.queues[usize::from(level)].push(pos);
    }

    /// Queues the blocks that emit light in a chunk.
    fn sources(&mut self, area: &LightArea, pos: ChunkPos) {
        let Some(chunk) = area.cell(pos.x, pos.z).and_then(|cell| area.chunk(cell)) else {
            return;
        };
        let emission = |id| BlockState::from_id(id).map_or(0, BlockState::light_emission);
        for (i, section) in chunk.sections().iter().enumerate() {
            if !section.blocks().maybe_has(|id| emission(id) > 0) {
                continue;
            }
            self.states.resize(4096, 0);
            section.blocks().unpack(&mut self.states);
            let y = chunk.min_y() + i as i32 * 16;
            for index in 0..4096 {
                let level = emission(self.states[index]);
                if level > 0 {
                    let i = index as i32;
                    let block = [
                        pos.x * 16 + (i & 15),
                        y + (i >> 8),
                        pos.z * 16 + (i >> 4 & 15),
                    ];
                    self.queue(level, block);
                }
            }
        }
    }

    /// The block `from`, at level `level`, lights its neighbor `to` in `direction` if that is more
    /// than its `current` level: the level received. `state` keeps the state of `from`, read at
    /// most once.
    #[inline(always)]
    fn received(
        area: &LightArea,
        level: u8,
        (from, state): (Pos, &mut Option<BlockState>),
        (cell, to, current): (usize, Pos, u8),
        direction: usize,
    ) -> Option<u8> {
        // Before reading states: light loses at least 1 per block.
        if level <= current.saturating_add(1) {
            return None;
        }
        let into = area.state(cell, to[0], to[1], to[2])?;
        let passed = level.saturating_sub(into.light_dampening().max(1));
        if passed <= current {
            return None;
        }
        if state.is_none() {
            *state = area.state(
                area.cell(from[0] >> 4, from[2] >> 4)?,
                from[0],
                from[1],
                from[2],
            );
        }
        (!faces_block((*state)?, into, direction)).then_some(passed)
    }

    /// The block `from`, at level `level`, toward `to`: queues `to` at what it receives from it.
    pub(super) fn offer<const SKY: bool>(
        &mut self,
        area: &LightArea,
        level: u8,
        from: Pos,
        to: Pos,
        direction: usize,
    ) {
        let [x, y, z] = to;
        let Some(cell) = area.cell(x >> 4, z >> 4) else {
            return;
        };
        let Some(current) = area.level(cell, x, y, z) else {
            return;
        };
        let to_cell = (cell, to, current);
        if let Some(passed) = Self::received(area, level, (from, &mut None), to_cell, direction) {
            self.queue(passed, to);
        }
        if SKY {
            self.offer_under(area, level, from, to);
        }
    }

    /// Sky also passes sideways under `from`, through its sections that are not kept, as soon as
    /// `from` gives `to` its level. A section that is not kept has no neighbor with blocks: `from`
    /// and `to` are air, and the passed level is one less.
    fn offer_under(&mut self, area: &LightArea, level: u8, from: Pos, to: Pos) {
        let Some((cell, [x, _, z], bottom)) = sky::under(area, from, to) else {
            return;
        };
        let Some(current) = area.level(cell, to[0], to[1], to[2]) else {
            return;
        };
        let passed = level.saturating_sub(1);
        if passed == 0 || passed < current {
            return;
        }
        for y in bottom..from[1] {
            if area.level(cell, x, y, z).is_some() {
                self.queue(passed, [x, y, z]);
            }
        }
    }

    /// Queues the blocks on the edge of chunk `pos` at the level the neighboring chunk gives them,
    /// if it is to be pulled.
    fn pull<const SKY: bool>(&mut self, area: &LightArea, pos: ChunkPos) {
        for (direction, [dx, dy, dz]) in STEPS.into_iter().enumerate() {
            let (nx, nz) = (pos.x + dx, pos.z + dz);
            let pulled = |&cell: &usize| dy == 0 && area.pulls_from(cell);
            let Some(cell) = area.cell(nx, nz).filter(pulled) else {
                continue;
            };
            for section in 0..area.sections {
                if matches!(
                    area.light(cell, section),
                    Some(
                        SectionLight::Absent
                            | SectionLight::Waiting(_)
                            | SectionLight::Uniform(0 | 1)
                    )
                ) {
                    continue;
                }
                let bottom = area.section_y(section);
                for y in bottom..bottom + 16 {
                    for along in 0..16 {
                        // The face of the neighbor turned toward `pos`.
                        let edge = |d: i32| match d {
                            0 => along,
                            1 => 0,
                            _ => 15,
                        };
                        let from = [nx * 16 + edge(dx), y, nz * 16 + edge(dz)];
                        let to = [from[0] - dx, y, from[2] - dz];
                        // A sky source already has 15: nothing to offer it.
                        let source = |c| y >= area.lowest(c, to[0], to[2]);
                        if SKY && area.cell(pos.x, pos.z).is_some_and(source) {
                            continue;
                        }
                        if let Some(level @ 2..) = area.level(cell, from[0], y, from[2]) {
                            // The opposite of the neighbor's direction: toward `pos`.
                            self.offer::<SKY>(area, level, from, to, direction ^ 1);
                        }
                    }
                }
            }
        }
    }

    /// Spreads the queued light. A block only lights weaker than itself: the queues are emptied
    /// from 15 to 1, and none grows while it is being emptied.
    pub(super) fn spread<const SKY: bool>(&mut self, area: &mut LightArea) {
        let mut opened = mem::take(&mut self.opened);
        for &(pos, directions) in &opened {
            let mut state = None;
            for direction in (0..STEPS.len()).filter(|d| directions & 1 << d != 0) {
                self.give::<SKY>(area, 15, (pos, &mut state), direction);
            }
        }
        opened.clear();
        self.opened = opened;
        for level in (1..=15).rev() {
            let mut queue = mem::take(&mut self.queues[usize::from(level)]);
            for &pos in &queue {
                self.shine::<SKY>(area, pos, level);
            }
            queue.clear();
            self.queues[usize::from(level)] = queue;
        }
    }

    /// Gives a block its level if it does not have it yet, then lights its neighbors. A block that
    /// already has better is queued higher up.
    fn shine<const SKY: bool>(&mut self, area: &mut LightArea, pos: Pos, level: u8) {
        let [x, y, z] = pos;
        let Some(cell) = area.cell(x >> 4, z >> 4) else {
            return;
        };
        let Some(current) = area.level(cell, x, y, z) else {
            return;
        };
        if current > level {
            return;
        }
        if current < level {
            area.set_level(cell, x, y, z, level);
        }
        if level == 1 {
            return;
        }
        let mut state = None;
        for direction in 0..STEPS.len() {
            self.give::<SKY>(area, level, (pos, &mut state), direction);
        }
    }

    /// The block `from`, at level `level`, lights its neighbor in `direction`.
    #[inline(always)]
    fn give<const SKY: bool>(
        &mut self,
        area: &mut LightArea,
        level: u8,
        (from, state): (Pos, &mut Option<BlockState>),
        direction: usize,
    ) {
        let next = step(from, STEPS[direction]);
        let [x, y, z] = next;
        let Some(next_cell) = area.cell(x >> 4, z >> 4) else {
            return;
        };
        let Some(current) = area.level(next_cell, x, y, z) else {
            return;
        };
        let to = (next_cell, next, current);
        if let Some(passed) = Self::received(area, level, (from, state), to, direction) {
            area.set_level(next_cell, x, y, z, passed);
            if passed > 1 {
                self.queue(passed, next);
            }
        }
        if SKY {
            self.offer_under(area, level, from, next);
        }
    }
}
