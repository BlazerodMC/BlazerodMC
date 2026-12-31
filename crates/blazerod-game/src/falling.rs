//! A block falling as an entity (`FallingBlockEntity`): its body and its flight. Where it lands
//! is the game's to say (`game/falling.rs`).

mod nbt;

use std::ops::{Deref, DerefMut};

use blazerod_data::{Block, BlockState, Fluid};
use blazerod_nbt::Compound;

use crate::block::{has_tag, is_water_at};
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
    /// It has crossed water, after which it hurts nothing: nobody asks again whether it is in
    /// it, as its entity has no tick of fluids.
    wet: bool,
    /// The cell of water it sticks in, which only concrete powder does.
    pub(crate) in_water: Option<[i32; 3]>,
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

/// The most cells looked at for one tick of fall, above the one it is in.
const CROSSED: i32 = 8;

/// Whether `block` falls when nothing holds it (`FallingBlock` and its kin).
pub(crate) fn falls(block: Block) -> bool {
    matches!(
        block.shape_update(),
        "FallingBlock" | "ConcretePowderBlock" | "BrushableBlock"
    )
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
            wet: false,
            in_water: None,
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
        if self.wet {
            self.body.fall_distance = 0.0;
        }
        let y = cell(self.position)[1];
        let outside = y <= *heights.start() || y > *heights.end();
        let lost = self.time > LIFETIME || self.time > LIFETIME_OUTSIDE && outside;
        self.in_water = self.water_met(world, above);
        if self.on_ground || lost || self.in_water.is_some() {
            return true;
        }
        self.pass_through(world, above);
        self.slow_down();
        false
    }

    /// The water which holds concrete powder back: what it is in, or when it is too fast to
    /// stop in each cell, the first source on the way down from `above`.
    fn water_met(&self, world: &impl BlockView, above: f64) -> Option<[i32; 3]> {
        if self.state.block().shape_update() != "ConcretePowderBlock" {
            return None;
        }
        let [x, y, z] = cell(self.position);
        let wet = |y| world.block_state(x, y, z).filter(|s| is_water_at(*s));
        if self.velocity.iter().map(|v| v * v).sum::<f64>() > 1.0 {
            let top = above.floor() as i32;
            let first = (y..=top.min(y.saturating_add(CROSSED))).rev().find(|&at| {
                // A source fills 8/9 of its cell, all of it under more water.
                let surface = f64::from(at)
                    + if wet(at + 1).is_some() {
                        1.0
                    } else {
                        8.0 / 9.0
                    };
                wet(at).is_some_and(|s| s.fluid() == Fluid::WATER) && self.position[1] < surface
            });
            if let Some(at) = first {
                return Some([x, at, z]);
            }
        }
        wet(y).map(|_| [x, y, z])
    }

    /// What the cells crossed on the way down from `above` do to the fall which goes on
    /// (`applyEffectsFromBlocks`).
    fn pass_through(&mut self, world: &impl BlockView, above: f64) {
        let [x, y, z] = cell(self.position);
        let top = (above + SIZE).floor() as i32;
        for crossed in y..=top.min(y.saturating_add(CROSSED)) {
            let Some(state) = world.block_state(x, crossed, z) else {
                continue;
            };
            self.wet |= is_water_at(state);
            // Only what the middle of the feet goes through resets.
            let passed = f64::from(crossed) <= above;
            if passed && has_tag(state.block(), "minecraft:fall_damage_resetting") {
                self.body.fall_distance = 0.0;
            }
        }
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
