//! A boat or a raft (`AbstractBoat`, `VehicleEntity`): where it is and the knocks it took.
//! The game places and breaks it (`game/boats.rs`); [`float`] is how one which nobody rows moves.

mod float;
mod nbt;

use std::ops::{Deref, DerefMut};

use blazerod_data::EntityType;
use blazerod_nbt::Compound;

use crate::body::Body;
use crate::container;
use crate::inventory::Slot;

/// `sized`.
pub(crate) const WIDTH: f64 = 1.375;
const HEIGHT: f64 = 0.5625;

/// Whether `name` is one of the boats and rafts.
pub(crate) fn is_boat(name: &str) -> bool {
    name.ends_with("_boat") || name.ends_with("_raft")
}

/// Whether it is one which carries a chest (`AbstractChestBoat`).
pub(crate) fn has_chest(name: &str) -> bool {
    name.ends_with("_chest_boat") || name.ends_with("_chest_raft")
}

#[derive(Debug, Clone)]
pub struct Boat {
    pub id: i32,
    pub uuid: u128,
    pub(crate) body: Body,
    /// Which wood.
    pub(crate) kind: EntityType,
    pub(crate) yaw: f32,
    /// The ticks of the shake which a knock gives, its side, and what the knocks add up to.
    pub(crate) shake: i32,
    pub(crate) side: i32,
    pub(crate) damage: f32,
    pub(crate) needs_sync: bool,
    /// What it shows has changed.
    pub(crate) dirty: bool,
    pub(crate) removed: bool,
    /// Who sits in it, the first of them first, and whether that has changed. Not saved.
    pub(crate) riders: Vec<i32>,
    pub(crate) riders_changed: bool,
    /// Whether a player sits first, whose client then moves it.
    pub(crate) manned: bool,
    /// Riders of its file which are of a kind we cannot hold: written back with it, and set
    /// down when it goes.
    pub(crate) stowed: Vec<Compound>,
    /// The oars in the water, left and right.
    pub(crate) paddles: [bool; 2],
    /// Where it was as the tick began: what a steerer may go is measured from here.
    pub(crate) tick_start: [f64; 3],
    /// Whether the last move of the one who steers ended on something.
    pub(crate) rests: bool,
    /// Where it was found at its last tick, and what [`Boat::float`] remembers between two.
    status: Option<float::Status>,
    water_level: f64,
    land_friction: f32,
    /// How fast it went down in its last movement (`lastYd`).
    last_fall: f64,
    /// The ticks spent wholly under water.
    under: u32,
    /// What its chest holds. None without a chest, or while its loot table is not drawn.
    pub(crate) cargo: Option<Box<[Slot]>>,
    /// The entry it was read from, for what is not held here.
    saved: Option<Box<Compound>>,
}

impl Deref for Boat {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Boat {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

impl Boat {
    #[must_use]
    pub fn new(id: i32, uuid: u128, kind: EntityType, position: [f64; 3]) -> Self {
        Self {
            id,
            uuid,
            body: Body::new(WIDTH, HEIGHT, position, [0.0; 3]),
            kind,
            yaw: 0.0,
            shake: 0,
            side: 1,
            damage: 0.0,
            needs_sync: false,
            dirty: false,
            removed: false,
            riders: Vec::new(),
            riders_changed: false,
            manned: false,
            stowed: Vec::new(),
            paddles: [false; 2],
            tick_start: [0.0; 3],
            rests: false,
            status: None,
            water_level: 0.0,
            land_friction: 0.0,
            last_fall: 0.0,
            under: 0,
            cargo: has_chest(kind.name()).then(|| vec![Slot::Empty; container::SLOTS].into()),
            saved: None,
        }
    }

    /// `setCustomName`: the one of the item it was made from.
    pub(crate) fn set_name(&mut self, name: blazerod_nbt::Tag) {
        let saved = self.saved.get_or_insert_with(Box::default);
        saved.insert("CustomName", name);
    }

    /// `hurtServer`: whether it breaks. Each point of damage counts for ten, and more than
    /// forty breaks it.
    pub(crate) fn knock(&mut self, damage: f32) -> bool {
        self.side = -self.side;
        self.shake = 10;
        self.damage += damage * 10.0;
        (self.dirty, self.needs_sync) = (true, true);
        self.damage > 40.0
    }

    /// The shake dies down, and a point of the knocks is forgotten each tick.
    pub(crate) fn tick(&mut self) {
        self.tick_start = self.body.position;
        if self.shake > 0 {
            self.shake -= 1;
            self.dirty = true;
        }
        if self.damage > 0.0 {
            self.damage -= 1.0;
            self.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests;
