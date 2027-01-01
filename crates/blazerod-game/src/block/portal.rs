//! The frame of a Nether portal (`PortalShape`) and what stands in it (`NetherPortalBlock`).
//! A chunk which is not loaded is neither room nor frame: no portal is found across it.

use std::ops::RangeInclusive;

use blazerod_data::{Block, BlockState};

use super::{Direction, has_tag};
use crate::collision::BlockView;

/// The most a portal measures, along it and up.
const LARGEST: i32 = 21;
const NARROWEST: i32 = 2;
const LOWEST: i32 = 3;

/// The portal of the axis `along_x`, or else z.
pub(crate) fn portal(along_x: bool) -> BlockState {
    let state = Block::NETHER_PORTAL.default_state();
    let axis = if along_x { "x" } else { "z" };
    state.with_property("axis", axis).unwrap_or(state)
}

/// The inside of a frame, measured from one cell of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shape {
    pub along_x: bool,
    /// The lowest cell of its west or north side.
    corner: [i32; 3],
    width: i32,
    height: i32,
    /// The cells which hold portal already.
    filled: i32,
}

impl Shape {
    /// `PortalShape.findAnyShape`: nothing if the cells around `pos` are in no whole frame.
    pub(crate) fn around(
        view: &impl BlockView,
        heights: &RangeInclusive<i32>,
        pos: [i32; 3],
        along_x: bool,
    ) -> Option<Self> {
        let read = |[x, y, z]: [i32; 3]| view.block_state(x, y, z);
        let open = |pos| {
            read(pos).is_some_and(|state| {
                state.air()
                    || has_tag(state.block(), "minecraft:fire")
                    || state.block() == Block::NETHER_PORTAL
            })
        };
        let frame = |pos| {
            read(pos).is_some_and(|state| has_tag(state.block(), "minecraft:nether_portal_frame"))
        };
        // West for the x axis, south for z: the way the width is measured from the corner.
        let ahead = |[x, y, z]: [i32; 3], steps: i32| match along_x {
            true => [x - steps, y, z],
            false => [x, y, z + steps],
        };
        let up = |[x, y, z]: [i32; 3], steps: i32| [x, y + steps, z];
        // The cells of a row from `from` up to the frame on the side `sign`, all over a frame.
        let reach = |from, sign: i32| {
            for steps in 0..=LARGEST {
                let at = ahead(from, sign * steps);
                if !open(at) {
                    return if frame(at) { steps } else { 0 };
                }
                if !frame(up(at, -1)) {
                    break;
                }
            }
            0
        };

        let floor = (*heights.start()).max(pos[1] - LARGEST);
        let mut bottom = pos;
        while bottom[1] > floor && open(up(bottom, -1)) {
            bottom[1] -= 1;
        }
        let back = reach(bottom, -1) - 1;
        if back < 0 {
            return None;
        }
        let corner = ahead(bottom, -back);
        let width = reach(corner, 1);
        if !(NARROWEST..=LARGEST).contains(&width) {
            return None;
        }
        let mut filled = 0;
        let mut height = 0;
        'rows: while height < LARGEST {
            let row = up(corner, height);
            if !frame(ahead(row, -1)) || !frame(ahead(row, width)) {
                break;
            }
            for step in 0..width {
                let at = ahead(row, step);
                if !open(at) {
                    break 'rows;
                }
                filled += i32::from(read(at)?.block() == Block::NETHER_PORTAL);
            }
            height += 1;
        }
        let roofed = (0..width).all(|step| frame(up(ahead(corner, step), height)));
        (height >= LOWEST && roofed).then_some(Self {
            along_x,
            corner,
            width,
            height,
            filled,
        })
    }

    /// `findEmptyPortalShape`: a frame with no portal yet, along x before z.
    pub(crate) fn unlit(
        view: &impl BlockView,
        heights: &RangeInclusive<i32>,
        pos: [i32; 3],
    ) -> Option<Self> {
        [true, false].into_iter().find_map(|along_x| {
            Self::around(view, heights, pos, along_x).filter(|shape| shape.filled == 0)
        })
    }

    pub(crate) fn complete(self) -> bool {
        self.filled == self.width * self.height
    }

    /// The cells inside, row by row from the corner.
    pub(crate) fn cells(self) -> impl Iterator<Item = [i32; 3]> {
        let [x, y, z] = self.corner;
        (0..self.height).flat_map(move |up| {
            (0..self.width).map(move |step| match self.along_x {
                true => [x - step, y + up, z],
                false => [x, y + up, z + step],
            })
        })
    }
}

/// `NetherPortalBlock.updateShape`: a portal whose frame is no longer whole goes, unless the
/// change is at a side of its other axis or is portal.
pub(super) fn shape(
    view: &impl BlockView,
    heights: &RangeInclusive<i32>,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
    next: BlockState,
) -> BlockState {
    let along_x = state == portal(true);
    let across = match towards {
        Direction::North | Direction::South => along_x,
        Direction::East | Direction::West => !along_x,
        _ => false,
    };
    let holds = across
        || next.block() == Block::NETHER_PORTAL
        || Shape::around(view, heights, pos, along_x).is_some_and(Shape::complete);
    if holds {
        state
    } else {
        Block::AIR.default_state()
    }
}
