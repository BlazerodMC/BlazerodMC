//! A primed TNT (`PrimedTnt`): its flight and its fuse. The game makes it (`game/tnt.rs`).

mod nbt;

use std::ops::{Deref, DerefMut};

use blazerod_data::{Block, BlockState};
use blazerod_nbt::Compound;

use crate::body::Body;
use crate::collision::{BlockView, Collider};
use crate::falling::AIR_DRAG;

/// `getDefaultGravity`.
const GRAVITY: f64 = 0.04;
/// `tnt` is as wide as it is tall.
pub(crate) const SIZE: f64 = 0.98;
/// `DEFAULT_FUSE_TIME`.
pub(crate) const FUSE: i32 = 80;
/// What one which stands keeps of its speed.
const LANDING: [f64; 3] = [0.7, -0.5, 0.7];

#[derive(Debug, Clone)]
pub struct Tnt {
    pub id: i32,
    pub uuid: u128,
    pub(crate) body: Body,
    /// The block it looks like.
    pub state: BlockState,
    /// Ticks left.
    pub(crate) fuse: i32,
    pub(crate) needs_sync: bool,
    /// What it shows has changed.
    pub(crate) dirty: bool,
    pub(crate) removed: bool,
    /// The UUID of who lit it.
    pub(crate) owner: Option<u128>,
    /// The entry it was read from, for what is not held here: its power.
    saved: Option<Box<Compound>>,
}

impl Deref for Tnt {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Tnt {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

impl Tnt {
    /// One at `position` with a full fuse, still.
    #[must_use]
    pub fn new(id: i32, uuid: u128, position: [f64; 3]) -> Self {
        Self {
            id,
            uuid,
            body: Body::new(SIZE, SIZE, position, [0.0; 3]),
            state: Block::TNT.default_state(),
            fuse: FUSE,
            needs_sync: false,
            dirty: false,
            removed: false,
            owner: None,
            saved: None,
        }
    }

    /// `explosion_power`, which only its entry says: 4 else, and no more than 128.
    pub(crate) fn power(&self) -> f32 {
        let saved = self.saved.as_ref();
        let power = saved.and_then(|saved| saved.get("explosion_power"));
        match power.and_then(blazerod_nbt::Tag::as_float) {
            Some(power) if !power.is_nan() => power.clamp(0.0, 128.0),
            _ => 4.0,
        }
    }

    pub(crate) fn tick(&mut self, world: &impl BlockView, collider: &mut Collider) {
        self.velocity[1] -= GRAVITY;
        self.body.travel(world, collider, false, GRAVITY);
        self.velocity = self.velocity.map(|v| v * AIR_DRAG);
        if self.on_ground {
            self.velocity = [0, 1, 2].map(|a| self.velocity[a] * LANDING[a]);
        }
        self.fuse = self.fuse.saturating_sub(1);
        self.dirty = true;
        // It goes without a blast until there are explosions (#952).
        self.removed = self.fuse <= 0;
    }
}
