//! The cloud a lingering potion leaves (`AreaEffectCloud`): it waits, shrinks, ends, and every
//! fifth tick gives its effects to those standing in it, which is the game's part.

use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

use blazerod_data::MobEffect;
use blazerod_nbt::{Compound, Tag};

use crate::body::Body;
use crate::effect::Instance;
use crate::game::potions::contents_of;

/// `AreaEffectCloud.HEIGHT`.
const HEIGHT: f64 = 0.5;
/// The widest a cloud gets, and the narrowest one which shrinks may be.
const WIDEST: f32 = 32.0;
const NARROWEST: f32 = 0.5;
/// The radius, wait and delay between two applications of a cloud which says nothing.
pub(crate) const RADIUS: f32 = 3.0;
const WAIT: i32 = 20;
const DELAY: i32 = 20;
/// The duration of a cloud which never ends.
pub(crate) const FOREVER: i32 = -1;
/// The ticks between two looks around.
const LOOKS_EVERY: i32 = 5;

#[derive(Debug, Clone)]
pub struct Cloud {
    pub id: i32,
    pub uuid: u128,
    pub(crate) body: Body,
    pub radius: f32,
    /// Ticks it lasts once it has waited.
    pub(crate) duration: i32,
    pub(crate) wait: i32,
    /// Ticks before the same one is given the effects again.
    pub(crate) reapplication: i32,
    pub(crate) duration_on_use: i32,
    pub(crate) radius_on_use: f32,
    pub(crate) radius_per_tick: f32,
    /// Ticks lived (`Age`).
    pub(crate) age: i32,
    pub owner: Option<u128>,
    /// The `potion_contents` it gives, and the scale of their durations. Set by
    /// [`Cloud::hold`], which keeps what follows from them.
    pub(crate) contents: Option<Tag>,
    pub(crate) effects: Vec<(MobEffect, Instance)>,
    /// Of its particles, opaque.
    pub(crate) color: i32,
    pub(crate) scale: f32,
    pub(crate) waiting: bool,
    /// Those given the effects, and the age from which they may be again. Not saved.
    pub(crate) victims: BTreeMap<i32, i32>,
    /// This tick it looks for those in it, for the game.
    pub(crate) looks: bool,
    pub(crate) needs_sync: bool,
    /// What the client is told of it has changed.
    pub(crate) dirty: bool,
    pub(crate) removed: bool,
    /// The saved entity it was read from: what we do not know of is written back.
    saved: Option<Box<Compound>>,
}

impl Deref for Cloud {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Cloud {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

/// A radius read or reached, within vanilla's bounds; what is no number is that of a new cloud.
fn bounded(radius: f32) -> f32 {
    match radius.is_nan() {
        true => RADIUS,
        false => radius.clamp(0.0, WIDEST),
    }
}

impl Cloud {
    /// One at `position`, as `summon` makes it.
    #[must_use]
    pub fn new(id: i32, uuid: u128, position: [f64; 3]) -> Self {
        let width = f64::from(RADIUS) * 2.0;
        Self {
            id,
            uuid,
            body: Body::new(width, HEIGHT, position, [0.0; 3]),
            radius: RADIUS,
            duration: FOREVER,
            wait: WAIT,
            reapplication: DELAY,
            duration_on_use: 0,
            radius_on_use: 0.0,
            radius_per_tick: 0.0,
            age: 0,
            owner: None,
            contents: None,
            effects: Vec::new(),
            color: contents_of(None).color() | !0x00FF_FFFF,
            scale: 1.0,
            waiting: false,
            victims: BTreeMap::new(),
            looks: false,
            needs_sync: false,
            dirty: false,
            removed: false,
            saved: None,
        }
    }

    /// What it gives from now on (`setPotionContents`): read once, for its effects and colour.
    pub(crate) fn hold(&mut self, contents: Option<Tag>) {
        let held = contents_of(contents.as_ref());
        self.color = held.color() | !0x00FF_FFFF;
        self.effects = held.effects;
        self.contents = contents;
    }

    pub(crate) fn set_radius(&mut self, radius: f32) {
        let radius = bounded(radius);
        self.dirty |= radius != self.radius;
        self.radius = radius;
        self.body.resize(f64::from(radius) * 2.0, HEIGHT);
    }

    /// Shrinks or grows by `by`; false once it is too narrow to stay.
    pub(crate) fn widen(&mut self, by: f32) -> bool {
        if by == 0.0 {
            return true;
        }
        let radius = self.radius + by;
        if radius < NARROWEST {
            self.removed = true;
            return false;
        }
        self.set_radius(radius);
        true
    }

    pub(crate) fn tick(&mut self) {
        self.age = self.age.saturating_add(1);
        if self.duration != FOREVER && self.age.saturating_sub(self.wait) >= self.duration {
            self.removed = true;
            return;
        }
        let waiting = self.age < self.wait;
        self.dirty |= waiting != self.waiting;
        self.waiting = waiting;
        if !waiting && self.widen(self.radius_per_tick) {
            self.looks = self.age % LOOKS_EVERY == 0;
        }
    }
}

mod nbt;

#[cfg(test)]
mod tests;
