//! Block light after changes and departures, with the result of `BlockLightEngine` and
//! `ThreadedLevelLightEngine`.
//!
//! Light that may have depended on a changed block is first turned off, step by step, as long as
//! the level decreases. Then the edges of that area, the turned-off sources and the changed blocks
//! give light back, and [`BlockLightEngine::spread`] spreads it all. The other blocks are not
//! revisited: a level left without a source after a departure goes no further.

use blazerod_data::BlockState;

use super::{
    area::LightArea,
    engine::{LightEngine, Pos, STEPS, UP, step},
    sky,
};
use crate::ChunkPos;

/// The changes the caller must report, those `LightEngine` retains: a block that no longer emits or
/// dampens the same way, or whose shape stops light, before or after.
#[must_use]
pub fn has_different_light_properties(old: BlockState, new: BlockState) -> bool {
    let levels = |state: BlockState| (state.light_emission(), state.light_dampening());
    old != new
        && (levels(old) != levels(new)
            || old.shape_light_occlusion()
            || new.shape_light_occlusion())
}

/// In the queue of turned-off blocks, a sky source that changed: a 15, which does not touch the
/// block above.
const CHANGED_SOURCE: u8 = 16;

/// What a block emits by itself. The sky only has its sources, written by columns, and an unlit
/// chunk emits nothing.
fn emission<const SKY: bool>(area: &LightArea, cell: usize, state: BlockState) -> u8 {
    if SKY || !area.is_lit(cell) {
        0
    } else {
        state.light_emission()
    }
}

impl LightEngine {
    /// After block changes, already written in the chunks. As for `LevelChunk`, the caller gives in
    /// `blocks` the positions `x, y, z` whose states differ according to
    /// [`has_different_light_properties`], and in `sections` (chunk `x`, section `y`, chunk `z`)
    /// the sections that became empty or non-empty.
    ///
    /// The returned sections include all those whose light changed, except removed sections.
    pub fn update(
        &mut self,
        area: &mut LightArea,
        blocks: &[[i32; 3]],
        sections: &[[i32; 3]],
    ) -> &[(ChunkPos, usize)] {
        if area.is_sky() {
            self.update_in::<true>(area, blocks, sections);
        } else {
            self.update_in::<false>(area, blocks, sections);
        }
        self.finish(area)
    }

    fn update_in<const SKY: bool>(
        &mut self,
        area: &mut LightArea,
        blocks: &[[i32; 3]],
        sections: &[[i32; 3]],
    ) {
        for &[x, y, z] in sections {
            if !area.gone(x, z) {
                area.check_window(x, z);
                let range = area.around_section(y);
                area.create(x, z, range);
            }
        }
        for &pos in blocks {
            let (x, z) = (pos[0] >> 4, pos[2] >> 4);
            if !area.gone(x, z) {
                area.check_window(x, z);
                if SKY {
                    self.source_column(area, pos);
                }
                self.changed_block::<SKY>(area, pos);
            }
        }
        self.put_out::<SKY>(area);
        self.fill_holes::<SKY>(area);
        self.spread::<SKY>(area);
        for &[x, y, z] in sections {
            if !area.gone(x, z) {
                let range = area.around_section(y);
                area.drop_unused(x, z, range);
            }
        }
    }

    /// After chunks leave, which are no longer in `area`: the sections their neighbors only kept
    /// for them are removed. The remaining levels do not change.
    pub fn remove(&self, area: &mut LightArea, chunks: &[ChunkPos]) {
        for pos in chunks {
            area.check_window(pos.x, pos.z);
            area.drop_unused(pos.x, pos.z, 0..area.sections);
        }
    }

    /// A block brighter than what it now emits is turned off: its light may no longer hold.
    /// Otherwise it keeps it, even if it came through a face it now closes: vanilla does the same.
    fn changed_block<const SKY: bool>(&mut self, area: &mut LightArea, pos: Pos) {
        let [x, y, z] = pos;
        let Some(cell) = area.cell(x >> 4, z >> 4) else {
            return;
        };
        let Some(level) = area.level(cell, x, y, z) else {
            return;
        };
        let Some(state) = area.state(cell, x, y, z) else {
            return;
        };
        if SKY && area.is_lit(cell) && y >= area.lowest(cell, x, z) {
            // A source keeps its 15, but what it lit must be reconsidered. As in vanilla, the block
            // above, which is a source too, is not part of it: neither turned off nor turned back
            // on.
            self.dark.push_back((pos, CHANGED_SOURCE));
            if level == 15 {
                self.opened.push((pos, !(1 << UP)));
            }
            return;
        }
        if level > emission::<SKY>(area, cell, state) {
            area.set_level(cell, x, y, z, 0);
            self.dark.push_back((pos, level));
        }
        self.holes.push(pos);
    }

    /// Turns off what is weaker than each turned-off neighbor, faces ignored since they may have
    /// changed. A block that holds through its own emission stays, and re-spreads it.
    fn put_out<const SKY: bool>(&mut self, area: &mut LightArea) {
        while let Some((pos, was)) = self.dark.pop_front() {
            let source = SKY && was == CHANGED_SOURCE;
            let was = was.min(15);
            for (direction, offset) in STEPS.into_iter().enumerate() {
                if source && direction == UP {
                    continue;
                }
                let next = step(pos, offset);
                let [x, y, z] = next;
                let Some(cell) = area.cell(x >> 4, z >> 4) else {
                    continue;
                };
                let Some(level @ 1..) = area.level(cell, x, y, z) else {
                    continue;
                };
                if level >= was {
                    if level > 1 {
                        self.borders.push((pos, direction as u8));
                    }
                    continue;
                }
                let Some(state) = area.state(cell, x, y, z) else {
                    continue;
                };
                let emission = emission::<SKY>(area, cell, state);
                if !SKY && emission >= level {
                    // Vanilla rewrites it: its sections are to be sent.
                    area.set_level(cell, x, y, z, level);
                    self.queue(emission, next);
                } else {
                    area.set_level(cell, x, y, z, 0);
                    self.dark.push_back((next, level));
                    if emission > 0 {
                        self.queue(emission, next);
                    }
                    if SKY {
                        self.put_out_under(area, pos, next, level);
                    }
                }
            }
        }
    }

    /// What `from` was lighting sideways below its sections that are not kept, via `to`, goes out.
    fn put_out_under(&mut self, area: &mut LightArea, from: Pos, to: Pos, was: u8) {
        let Some((cell, [x, _, z], bottom)) = sky::under(area, from, to) else {
            return;
        };
        for y in bottom..from[1] {
            if matches!(area.level(cell, x, y, z), Some(1..)) {
                area.set_level(cell, x, y, z, 0);
                self.dark.push_back(([x, y, z], was));
            }
        }
    }

    /// Queues what the turned-off area receives through its edges, and what each changed block
    /// emits or receives: its shape may have opened.
    fn fill_holes<const SKY: bool>(&mut self, area: &LightArea) {
        while let Some((pos, direction)) = self.borders.pop() {
            self.offer_from::<SKY>(area, pos, usize::from(direction));
        }
        while let Some(pos) = self.holes.pop() {
            let [x, y, z] = pos;
            let emission = area.cell(x >> 4, z >> 4).and_then(|cell| {
                let state = area.state(cell, x, y, z)?;
                Some(emission::<SKY>(area, cell, state))
            });
            if let Some(emission @ 1..) = emission {
                self.queue(emission, pos);
            }
            for direction in 0..STEPS.len() {
                self.offer_from::<SKY>(area, pos, direction);
            }
        }
    }

    /// The neighbor of `pos` in `direction` offers it its light.
    fn offer_from<const SKY: bool>(&mut self, area: &LightArea, pos: Pos, direction: usize) {
        let from = step(pos, STEPS[direction]);
        let [x, y, z] = from;
        let level = area
            .cell(x >> 4, z >> 4)
            .and_then(|cell| area.level(cell, x, y, z));
        if let Some(level @ 2..) = level {
            // From the neighbor toward the block: the opposite direction.
            self.offer::<SKY>(area, level, from, pos, direction ^ 1);
        }
    }
}
