//! What hangs on a face of a block: item frames (`ItemFrame`, `GlowItemFrame`). The game hangs
//! them, takes them down and answers clicks on them (`game/frames.rs`).

mod nbt;

use std::ops::{Deref, DerefMut};

use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};

use crate::block::Direction;
use crate::body::Body;
use crate::collision::Bounds;
use crate::inventory::Stack;

/// The sides of a frame, and how thick it is.
const WIDE: f64 = 0.75;
const THICK: f64 = 0.0625;
/// From the middle of its cell to that of a frame, towards what holds it.
const BACK: f64 = 0.46875;
/// The ticks between two looks at what holds it, less the one which looks.
const CHECK_INTERVAL: u32 = 100;

#[derive(Debug, Clone)]
pub struct Frame {
    pub id: i32,
    pub uuid: u128,
    /// Its place is the middle of the underside of its box.
    pub(crate) body: Body,
    pub glow: bool,
    /// The cell it is in.
    pub block: [i32; 3],
    /// The way it looks: away from what holds it.
    pub facing: Direction,
    /// What it shows, one of it.
    pub item: Option<Stack>,
    /// How far that is turned, in eighths.
    pub rotation: u8,
    pub(crate) drop_chance: f32,
    /// Set by a command: nothing takes it down, turns it or empties it.
    pub(crate) fixed: bool,
    pub(crate) invisible: bool,
    since_check: u32,
    /// What it shows has changed.
    pub(crate) dirty: bool,
    pub(crate) removed: bool,
    /// The entry it was read from, for what is not held here.
    saved: Option<Box<Compound>>,
}

impl Deref for Frame {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Frame {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

/// The box of a frame looking `facing` from the cell `block`.
pub(crate) fn frame_box(block: [i32; 3], facing: Direction) -> Bounds {
    let step = facing.from([0; 3]);
    let middle: [f64; 3] =
        std::array::from_fn(|a| f64::from(block[a]) + 0.5 - f64::from(step[a]) * BACK);
    let half: [f64; 3] = std::array::from_fn(|a| if step[a] == 0 { WIDE } else { THICK } / 2.0);
    Bounds {
        min: std::array::from_fn(|a| middle[a] - half[a]),
        max: std::array::from_fn(|a| middle[a] + half[a]),
    }
}

impl Frame {
    /// An empty one in the cell `block`, looking `facing`.
    #[must_use]
    pub fn new(id: i32, uuid: u128, glow: bool, block: [i32; 3], facing: Direction) -> Self {
        let bounds = frame_box(block, facing);
        let size = |a: usize| bounds.max[a] - bounds.min[a];
        let position = [
            (bounds.min[0] + bounds.max[0]) / 2.0,
            bounds.min[1],
            (bounds.min[2] + bounds.max[2]) / 2.0,
        ];
        // A box of the other entities is as deep as it is wide: the thin side of one on a wall
        // is `frame_box`'s to say.
        let width = size(0).max(size(2));
        Self {
            id,
            uuid,
            body: Body::new(width, size(1), position, [0.0; 3]),
            glow,
            block,
            facing,
            item: None,
            rotation: 0,
            drop_chance: 1.0,
            fixed: false,
            invisible: false,
            since_check: 0,
            dirty: false,
            removed: false,
            saved: None,
        }
    }

    pub(crate) fn kind(&self) -> EntityType {
        if self.glow {
            EntityType::GLOW_ITEM_FRAME
        } else {
            EntityType::ITEM_FRAME
        }
    }

    /// `Invulnerable`, which a creative player alone goes through.
    pub(crate) fn invulnerable(&self) -> bool {
        self.tag("Invulnerable").and_then(Tag::as_int).unwrap_or(0) != 0
    }

    /// `BlockAttachedEntity.setPos`: to the cell which holds `position`, box and all.
    pub(crate) fn move_to(&mut self, position: [f64; 3]) {
        self.block = position.map(|c| c.floor() as i32);
        let bounds = frame_box(self.block, self.facing);
        self.body.position = [
            (bounds.min[0] + bounds.max[0]) / 2.0,
            bounds.min[1],
            (bounds.min[2] + bounds.max[2]) / 2.0,
        ];
        self.dirty = true;
    }

    /// Whether this is the tick at which it looks at what holds it (`BlockAttachedEntity`).
    pub(crate) fn tick(&mut self) -> bool {
        let due = self.since_check >= CHECK_INTERVAL;
        self.since_check = if due { 0 } else { self.since_check + 1 };
        due
    }
}

crate::entities::described::kept!(Frame, Compound::new);
