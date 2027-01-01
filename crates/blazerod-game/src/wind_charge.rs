//! A wind charge in flight (`AbstractWindCharge`, `AbstractHurtingProjectile.tick`): it goes
//! straight, at the same speed through air and water, until it meets something.

use std::ops::{Deref, DerefMut};

use blazerod_data::EntityType;
use blazerod_nbt::Compound;

use crate::arrow::{FASTEST, Target, clear_of_owner, facing, lerp_rotation, margin_of};
use crate::body::Body;
use crate::collision::BlockView;
use crate::raycast::clip_including_border;
use crate::thrown::{Struck, first_met};

pub(crate) const SIZE: f64 = 0.3125;

#[derive(Debug, Clone)]
pub struct WindCharge {
    pub id: i32,
    pub uuid: u128,
    pub(crate) body: Body,
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub owner: Option<u128>,
    /// The entity ID of the owner, for the spawn packet; 0 if unknown.
    pub(crate) owner_id: i32,
    pub(crate) left_owner: bool,
    /// Whether it is that of a breeze (`breeze_wind_charge`).
    pub(crate) breeze: bool,
    /// Ticks lived (`tickCount`).
    ticks: u32,
    /// What it met in this tick, for the game.
    pub(crate) struck: Option<Struck>,
    pub(crate) needs_sync: bool,
    pub(crate) removed: bool,
    /// The saved entity it was read from: what we do not know of is written back.
    saved: Option<Box<Compound>>,
}

impl Deref for WindCharge {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for WindCharge {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

impl WindCharge {
    /// One at `position`, still.
    pub(crate) fn new(id: i32, uuid: u128, position: [f64; 3]) -> Self {
        Self {
            id,
            uuid,
            body: Body::new(SIZE, SIZE, position, [0.0; 3]),
            yaw: 0.0,
            pitch: 0.0,
            owner: None,
            owner_id: 0,
            left_owner: false,
            breeze: false,
            ticks: 0,
            struck: None,
            needs_sync: false,
            removed: false,
            saved: None,
        }
    }

    pub(crate) fn kind(&self) -> EntityType {
        match self.breeze {
            true => EntityType::BREEZE_WIND_CHARGE,
            false => EntityType::WIND_CHARGE,
        }
    }

    /// Sets it going at `velocity`, turned that way.
    pub(crate) fn launch(&mut self, velocity: [f64; 3]) {
        [self.yaw, self.pitch] = facing(velocity);
        self.velocity = velocity.map(|v| v.clamp(-FASTEST, FASTEST));
        self.needs_sync = true;
    }

    /// One tick. `min_y` is the lowest height of the dimension.
    pub(crate) fn tick(&mut self, world: &impl BlockView, min_y: i32, targets: &[Target]) {
        self.ticks = self.ticks.saturating_add(1);
        let movement = self.velocity;
        let from = self.position;
        let to = std::array::from_fn(|a| from[a] + movement[a]);
        let block = clip_including_border(world, from, to);
        let end = block.as_ref().map_or(to, |stop| stop.at);
        let owner = self.owner.filter(|_| !self.left_owner);
        let met = first_met(targets, from, end, margin_of(self.ticks), owner);
        self.position = met.map_or(end, |(_, at)| at);
        let [yaw, pitch] = facing(movement);
        self.yaw = lerp_rotation(self.yaw, yaw);
        self.pitch = lerp_rotation(self.pitch, pitch);
        self.left_owner =
            self.left_owner || clear_of_owner(self.owner, self.bounds(), movement, targets);
        self.struck = match met {
            Some((id, _)) => Some(Struck::Entity(id)),
            None => block.map(|stop| Struck::Block(stop.cell, stop.face)),
        };
        self.removed |= self.position[1] < f64::from(min_y - 64);
    }
}

pub(crate) mod nbt;
