//! Sky light: what `SkyLightEngine`, `SkyLightSectionStorage` and `ChunkSkyLightSources` make
//! visible.
//!
//! # Rules
//!
//! - A **contact** between two stacked blocks stops the sky if the lower one dampens light, or if
//!   the two faces cover the square. Each column has a lowest source: the top of the highest
//!   contact that stops it ([`SkySources`]). Above, everything is a source, at level 15.
//! - Elsewhere, light follows the same rule as block light: the neighbor's level minus the
//!   dampening (at least 1), if the faces let light through. So 15 only descends through sources.
//! - A section that is not kept below the top of its column has no light of its own: sideways, the
//!   bottom block of the kept section above applies over its whole height.
//! - A created section takes the bottom layer of the kept section above, otherwise 15.
//! - A column that is not loaded is a wall, and counts as "source everywhere" when deciding which
//!   neighboring sources have something to light.

use blazerod_data::{Block, BlockState};

use super::{
    DOWN,
    area::LightArea,
    engine::{LightEngine, Pos, STEPS},
    faces_block,
};
use crate::chunk::Chunk;

/// The whole column is a source, below the world included.
const ALL: i16 = i16::MIN;

/// For each column of a chunk, the ordinate of its lowest sky source.
///
/// As in vanilla, it is computed in one go at load ([`SkySources::new`]), then corrected on each
/// written block ([`SkySources::update`]). The two do not look at exactly the same contacts: one
/// cannot replace the other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkySources(Box<[i16; 256]>);

/// Does the contact between `top` and `bottom` stop the sky?
fn stops(top: BlockState, bottom: BlockState) -> bool {
    bottom.light_dampening() != 0 || faces_block(top, bottom, DOWN)
}

impl SkySources {
    /// The sources of a chunk. An empty section is skipped in one block, along with the contact
    /// separating it from the non-empty section above it.
    #[must_use]
    pub fn new(chunk: &Chunk) -> Self {
        let sections = chunk.sections();
        let filled = |i: usize| sections[i].counts().non_empty != 0;
        let mut lowest = Box::new([ALL; 256]);
        let Some(top) = (0..sections.len()).rfind(|&i| filled(i)) else {
            return Self(lowest);
        };
        let air = Block::AIR.default_state();
        for (column, lowest) in lowest.iter_mut().enumerate() {
            let (x, z) = ((column & 15) as i32, (column >> 4) as i32);
            let mut above = air;
            'column: for i in (0..=top).rev() {
                if !filled(i) {
                    above = air;
                    continue;
                }
                let bottom = chunk.min_y() + i as i32 * 16;
                for y in (bottom..bottom + 16).rev() {
                    let state = chunk.block(x, y, z);
                    if stops(above, state) {
                        *lowest = (y + 1) as i16;
                        break 'column;
                    }
                    above = state;
                }
            }
        }
        Self(lowest)
    }

    /// After writing the block `x, y, z` in `chunk`, to be called for each block whose states
    /// differ according to [`super::has_different_light_properties`], before writing the next one.
    pub fn update(&mut self, chunk: &Chunk, x: i32, y: i32, z: i32) {
        let column = (z & 15) << 4 | (x & 15);
        let floor = chunk.min_y() - 1;
        let stored = &mut self.0[column as usize];
        let current = if *stored == ALL {
            floor
        } else {
            i32::from(*stored)
        };
        let state = |y| chunk.block(x & 15, y, z & 15);
        // The two contacts of the block: with the one above, then the one below.
        for top in [y + 1, y] {
            let found = if stops(state(top), state(top - 1)) {
                (top > current).then_some(top)
            } else {
                (top == current).then(|| {
                    // The source was here: the next contact lower down, down to that with the air
                    // below the world.
                    let below = (floor + 1..top).rev();
                    let mut contacts = below.filter(|&y| stops(state(y), state(y - 1)));
                    contacts.next().unwrap_or(floor)
                })
            };
            if let Some(found) = found {
                *stored = if found == floor { ALL } else { found as i16 };
                return;
            }
        }
    }

    /// The lowest source of the column of block `x, z`, `i32::MIN` if all are.
    #[must_use]
    pub fn lowest(&self, x: i32, z: i32) -> i32 {
        let lowest = self.0[((z & 15) << 4 | (x & 15)) as usize];
        if lowest == ALL {
            i32::MIN
        } else {
            i32::from(lowest)
        }
    }

    /// The highest of these sources.
    pub(super) fn highest(&self) -> i32 {
        let highest = *self.0.iter().max().expect("256 columns");
        if highest == ALL {
            i32::MIN
        } else {
            i32::from(highest)
        }
    }
}

/// The highest lowest source of the four neighboring columns.
fn beside(area: &LightArea, x: i32, z: i32) -> i32 {
    [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]
        .into_iter()
        .map(|(x, z)| {
            let cell = area.cell(x >> 4, z >> 4);
            cell.map_or(i32::MIN, |cell| area.lowest(cell, x, z))
        })
        .max()
        .expect("four neighbors")
}

impl LightEngine {
    /// Writes the sources of an arriving chunk and has them light, but only toward what is not a
    /// source according to the columns: downward from the lowest one, sideways toward a column
    /// whose sources start higher. A block left dark in a column of sources therefore does not
    /// light up again, as in vanilla.
    pub(super) fn open_sky(&mut self, area: &mut LightArea, cell: usize) {
        let Some(chunk) = area.chunk(cell) else {
            return;
        };
        let (cx, cz) = (chunk.pos().x * 16, chunk.pos().z * 16);
        area.write_sources(cell);
        let floor = area.section_y(0);
        let ceiling = area.section_y(area.sections);
        for index in 0..256 {
            let (x, z) = (cx + (index & 15), cz + (index >> 4));
            let lowest = area.lowest(cell, x, z);
            let beside = STEPS.map(|[dx, _, dz]| {
                if (dx, dz) == (0, 0) {
                    return i32::MIN;
                }
                let next = area.cell((x + dx) >> 4, (z + dz) >> 4);
                next.map_or(i32::MIN, |next| area.lowest(next, x + dx, z + dz))
            });
            let highest = beside.into_iter().fold(lowest.saturating_add(1), i32::max);
            for y in lowest.max(floor)..highest.min(ceiling) {
                // Upward, `beside` is `i32::MIN`: everything there is a source.
                let mut directions = 0;
                for (direction, [_, dy, _]) in STEPS.into_iter().enumerate() {
                    let below = dy == -1 && y == lowest;
                    if below || y < beside[direction] {
                        directions |= 1 << direction;
                    }
                }
                if area.level(cell, x, y, z).is_some() {
                    self.opened.push(([x, y, z], directions));
                }
            }
        }
    }

    /// After a change in the column of block `x, z`: the blocks below its lowest source are no
    /// longer sources, those above become sources.
    pub(super) fn source_column(&mut self, area: &mut LightArea, [x, _, z]: Pos) {
        // An unlit column has no source.
        let Some(cell) = area.cell(x >> 4, z >> 4).filter(|&cell| area.is_lit(cell)) else {
            return;
        };
        let lowest = area.lowest(cell, x, z);
        let floor = area.section_y(0);
        let ceiling = area.section_y(area.sections);
        for y in (floor..lowest).rev() {
            match area.level(cell, x, y, z) {
                None => {}
                Some(15) => {
                    area.set_level(cell, x, y, z, 0);
                    self.dark.push_back(([x, y, z], 15));
                }
                Some(_) => break,
            }
        }
        let beside = beside(area, x, z);
        for y in lowest.max(floor)..ceiling {
            match area.level(cell, x, y, z) {
                None => {}
                Some(15) => break,
                Some(_) => {
                    area.set_level(cell, x, y, z, 15);
                    if y < beside || y == lowest {
                        self.queue(15, [x, y, z]);
                    }
                }
            }
        }
    }
}

/// The cells the block `from` reaches sideways through the sections not kept below it, when its
/// neighbor `to` is in another section: those of the column of `to`, at the same heights, in the
/// kept sections.
pub(super) fn under(area: &LightArea, [x, y, z]: Pos, to: Pos) -> Option<(usize, Pos, i32)> {
    let crosses = (x >> 4, z >> 4) != (to[0] >> 4, to[2] >> 4);
    if y & 15 != 0 || !crosses {
        return None;
    }
    let from = area.cell(x >> 4, z >> 4)?;
    let mut bottom = y;
    while bottom > area.section_y(0) && area.level(from, x, bottom - 16, z).is_none() {
        bottom -= 16;
    }
    let cell = area.cell(to[0] >> 4, to[2] >> 4)?;
    (bottom < y).then_some((cell, to, bottom))
}
