//! A block falling as an entity (`FallingBlockEntity`): its body and its flight. Where it lands
//! is the game's to say (`game/falling.rs`).

mod nbt;

use std::ops::{Deref, DerefMut};

use blazerod_data::{Block, BlockState};
use blazerod_nbt::Compound;

use crate::body::{Body, cell};
use crate::collision::{BlockView, Collider};

/// `getDefaultGravity`.
const GRAVITY: f64 = 0.04;
/// `getAirDrag` of what has none of its own.
pub(crate) const AIR_DRAG: f64 = 0.98;
/// `falling_block` is as wide as it is tall.
const SIZE: f64 = 0.98;
/// Past these ticks in the air it is given up, sooner outside the build heights.
const LIFETIME: i32 = 600;
const LIFETIME_OUTSIDE: i32 = 100;

#[derive(Debug, Clone)]
pub struct FallingBlock {
    pub id: i32,
    pub uuid: u128,
    pub(crate) body: Body,
    /// The block it is, never waterlogged while it falls.
    pub state: BlockState,
    /// Ticks in the air (`Time`).
    pub(crate) time: i32,
    /// Whether it leaves its item when it cannot be set down (`DropItem`).
    pub(crate) drop_item: bool,
    /// The cell it fell from, which players are told.
    pub(crate) start: [i32; 3],
    pub(crate) needs_sync: bool,
    pub(crate) removed: bool,
    /// What it does to the living it lands on, for each block fallen and at most
    /// (`HurtEntities`, `FallHurtAmount`, `FallHurtMax`): nothing if `None`.
    pub(crate) hurts: Option<(f32, i32)>,
    /// It breaks where it lands (`CancelDrop`).
    pub(crate) cancel_drop: bool,
    /// The entry it was read from, for what is not held here.
    saved: Option<Box<Compound>>,
}

impl Deref for FallingBlock {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for FallingBlock {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

/// Whether `block` falls when nothing holds it (`FallingBlock` and its kin).
pub(crate) fn falls(block: Block) -> bool {
    matches!(block.shape_update(), "FallingBlock" | "ConcretePowderBlock")
}

/// The ticks `block` waits before it falls (`getDelayAfterPlace`).
pub(crate) fn delay(block: Block) -> i32 {
    if block == Block::DRAGON_EGG { 5 } else { 2 }
}

/// Whether a falling block goes through `state` (`FallingBlock.isFree`).
pub(crate) fn is_free(state: BlockState) -> bool {
    // Air, fire and liquids are all replaceable.
    state.replaceable()
}

impl FallingBlock {
    /// One made of `state` at `position`, still.
    #[must_use]
    pub fn new(id: i32, uuid: u128, position: [f64; 3], state: BlockState) -> Self {
        Self {
            id,
            uuid,
            body: Body::new(SIZE, SIZE, position, [0.0; 3]),
            state,
            time: 0,
            drop_item: true,
            start: cell(position),
            needs_sync: false,
            removed: false,
            hurts: None,
            cancel_drop: false,
            saved: None,
        }
    }

    /// The flight of one tick. True when the game has to say what becomes of it: it stands on
    /// something, or it has been too long in the air. `heights` are the build heights.
    pub(crate) fn tick(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        heights: std::ops::RangeInclusive<i32>,
    ) -> bool {
        if self.state.air() {
            self.removed = true;
            return false;
        }
        self.time = self.time.saturating_add(1);
        self.velocity[1] -= GRAVITY;
        let above = self.position[1];
        self.body.travel(world, collider, false, GRAVITY);
        self.body.fall_distance += (above - self.position[1]).max(0.0);
        let y = cell(self.position)[1];
        let outside = y <= *heights.start() || y > *heights.end();
        let lost = self.time > LIFETIME || self.time > LIFETIME_OUTSIDE && outside;
        if self.on_ground || lost {
            return true;
        }
        self.slow_down();
        false
    }

    /// Whether it makes no sound (`Silent`), which only its entry says.
    pub(crate) fn silent(&self) -> bool {
        let silent = self.saved.as_ref().and_then(|saved| saved.get("Silent"));
        silent
            .and_then(blazerod_nbt::Tag::as_int)
            .is_some_and(|v| v != 0)
    }

    /// The drag of the air, at the end of a tick.
    pub(crate) fn slow_down(&mut self) {
        self.velocity = self.velocity.map(|v| v * AIR_DRAG);
    }
}
