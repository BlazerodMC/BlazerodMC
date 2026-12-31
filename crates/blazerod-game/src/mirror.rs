//! The mirror of an entity: what the clients that see it know about it, and the packets that bring
//! them to its current state.
//!
//! What vanilla lets one observe (`server/level/ServerEntity`, formats of `network/protocol/game`):
//! - a newcomer receives, in a batch, the entity as announced to the others, its data that differ
//!   from the default and its attributes;
//! - an announcement happens at a fixed interval, and without waiting after a push or a data
//!   change;
//! - it carries at most one placement packet: full when ground contact changes, every 400
//!   announcements or when the movement does not fit as relative; otherwise relative when the
//!   position has moved (and anyway one tick in 60), or rotation only;
//! - velocity is only sent after a push; data and attributes only when changed, also to the entity;
//!   head only if no full placement already carried it;
//! - in order: velocity, placement, data, attributes, head.
//!
//! An item on the ground differs: its velocity follows without a push, its movements are sent in
//! one step, and in full when a collision would keep the rounding of the relative form, and a
//! bounce starts the interval over.
//!
//! An arrow is as an orb, but each announcement places and turns it.
//!
//! No passenger, minecart or gliding: no entity here has any.

use blazerod_data::EntityType;
use blazerod_protocol::play::entity::{
    AddEntity, BundleDelimiter, Delta, DeltaStep, EntityKind, EntityPositionSync, MoveEntityPos,
    MoveEntityPosRot, MoveEntityRot, PositionPath, RotateHead, SetEntityData, SetEntityMotion,
    UpdateAttributes, VecDelta, position_delta,
};
use blazerod_protocol::play::{Angle, Clientbound, LpVec3, Vec3};
use blazerod_protocol::{List, Uuid, VarInt};

use crate::entity_data::{Attributes, SyncedData};

/// The position is sent even when motionless on ticks that are multiples of this.
const REFRESH_TICKS: u32 = 60;
/// Number of announcements after which the placement is sent in full again.
const REALIGN_AFTER: u32 = 400;
/// Square of the smallest announced movement, a `float` in vanilla.
const MIN_SHIFT: f64 = 7.629_394_5e-6_f32 as f64;
/// Square of the smallest announced velocity change, other than stopping.
const MIN_PUSH: f64 = 1.0e-7;

/// The state of an entity at announcement time.
#[derive(Debug, Clone, Copy)]
pub struct State {
    pub position: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub on_ground: bool,
    pub velocity: [f64; 3],
    /// The velocity has just been changed at once (jump), or `needsSync`.
    pub pushed: bool,
    /// The announcement interval starts over (`syncPosition`).
    pub sync_position: bool,
    /// The last movement was stopped horizontally, then vertically.
    pub collided: [bool; 2],
    /// Its position goes in full (`requiresPrecisePosition`).
    pub exact: bool,
}

/// A packet to those who see the entity, and to itself if `to_self`.
#[derive(Debug)]
pub struct Update {
    pub to_self: bool,
    pub packet: Clientbound<'static>,
}

/// What the clients have, the angles in network format.
#[derive(Debug, Clone)]
struct Shown {
    position: [f64; 3],
    /// Yaw and pitch.
    angles: [i8; 2],
    head: i8,
    velocity: [f64; 3],
    on_ground: bool,
}

/// The placement packet an announcement must carry.
enum Placement {
    Complete,
    Relative(Delta),
    Turn,
    Unchanged,
}

#[derive(Debug, Clone)]
pub struct Mirror {
    id: i32,
    /// `updateInterval` of the type.
    interval: u32,
    shown: Shown,
    /// Ticks lived.
    age: u32,
    /// The age at the last announcement, for the duration of the next step.
    announced_at: Option<u32>,
    /// Announcements since the last intended full placement.
    unaligned: u32,
    /// What is not alive: its velocity follows without a push, its movements go in one step.
    item: bool,
    /// An item on the ground: in full when a collision would keep the rounding.
    precise: bool,
    /// `trackDelta`: its velocity follows without a push.
    follows: bool,
    /// An arrow: its position and rotation go at each announcement, and whoever sees it is told
    /// who shot it.
    arrow: Option<i32>,
    /// The data of the spawn packet: who threw a thrown item, the state of a falling block.
    thrower: i32,
}

fn pack(degrees: f32) -> i8 {
    Angle::from_degrees(degrees).0
}

fn vec3([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3 { x, y, z }
}

pub(crate) fn lp([x, y, z]: [f64; 3]) -> LpVec3 {
    LpVec3 { x, y, z }
}

fn distance_squared(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum()
}

/// `ServerEntity.isFullPrecisionEncodingRequired`: a coordinate that a collision has stopped, or
/// its neighbor, is not a multiple of 1/4096.
fn keeps_rounding(state: &State, [dx, _, dz]: Delta) -> bool {
    let [x, _, z] = state
        .position
        .map(|c| (c * 4096.0 + 0.5).floor() / 4096.0 != c);
    let [horizontal, vertical] = state.collided;
    (vertical && (dx != 0 && x || dz != 0 && z)) || (horizontal && (dx != 0 && z || dz != 0 && x))
}

impl Mirror {
    #[must_use]
    pub fn new(id: i32, interval: u32, state: &State) -> Self {
        Self {
            id,
            interval,
            shown: Shown {
                position: state.position,
                angles: [pack(state.yaw), pack(state.pitch)],
                head: pack(state.head_yaw),
                velocity: state.velocity,
                on_ground: state.on_ground,
            },
            age: 0,
            announced_at: None,
            unaligned: 0,
            item: false,
            precise: false,
            follows: false,
            arrow: None,
            thrower: 0,
        }
    }

    /// The mirror of an arrow shot by the entity `owner`, 0 if unknown.
    #[must_use]
    pub fn arrow(id: i32, interval: u32, state: &State, owner: i32) -> Self {
        Self {
            arrow: Some(owner),
            ..Self::orb(id, interval, state)
        }
    }

    /// The mirror of an item thrown by the entity `owner`, 0 if unknown.
    #[must_use]
    pub fn thrown(id: i32, interval: u32, state: &State, owner: i32) -> Self {
        Self {
            thrower: owner,
            ..Self::living(id, interval, state)
        }
    }

    /// The mirror of a block falling: what it is made of goes with its spawn packet.
    #[must_use]
    pub fn falling(id: i32, interval: u32, state: &State, block: i32) -> Self {
        Self {
            thrower: block,
            ..Self::orb(id, interval, state)
        }
    }

    /// The mirror of a creature: its velocity follows, its movements go in steps.
    #[must_use]
    pub fn living(id: i32, interval: u32, state: &State) -> Self {
        Self {
            follows: true,
            ..Self::new(id, interval, state)
        }
    }

    /// The mirror of an item on the ground.
    #[must_use]
    pub fn item(id: i32, interval: u32, state: &State) -> Self {
        Self {
            precise: true,
            ..Self::orb(id, interval, state)
        }
    }

    /// The mirror of an experience orb.
    #[must_use]
    pub fn orb(id: i32, interval: u32, state: &State) -> Self {
        Self {
            item: true,
            ..Self::living(id, interval, state)
        }
    }

    /// The `add_entity` of a newcomer.
    #[must_use]
    pub fn add(&self, kind: EntityType, uuid: u128) -> Clientbound<'static> {
        let [yaw, pitch] = self.shown.angles.map(Angle);
        Clientbound::AddEntity(AddEntity {
            entity_id: VarInt(self.id),
            uuid: Uuid(uuid),
            kind: EntityKind(kind),
            position: vec3(self.shown.position),
            movement: lp(self.shown.velocity),
            x_rot: pitch,
            y_rot: yaw,
            head_y_rot: Angle(self.shown.head),
            data: VarInt(self.arrow.unwrap_or(self.thrower)),
        })
    }

    /// What makes the entity appear to a newcomer.
    #[must_use]
    pub fn appearance(
        &self,
        kind: EntityType,
        uuid: u128,
        data: &SyncedData,
        attributes: &Attributes,
    ) -> Vec<Clientbound<'static>> {
        let values = data.for_newcomer();
        let data = (!values.is_empty()).then(|| self.data(values));
        let attributes = attributes.all();
        let attributes = (!attributes.is_empty()).then(|| self.attributes(attributes));
        let bundle = || Clientbound::BundleDelimiter(BundleDelimiter {});
        [Some(bundle()), Some(self.add(kind, uuid))]
            .into_iter()
            .chain([data, attributes, Some(bundle())])
            .flatten()
            .collect()
    }

    /// One more tick: appends to `out` what this tick must announce. `state.pushed` is consumed: it
    /// is up to the caller to reset it to false.
    pub fn announce(
        &mut self,
        state: &State,
        data: &mut SyncedData,
        attributes: &mut Attributes,
        out: &mut Vec<Update>,
    ) {
        if !self.movement(state, data.has_changes(), out) {
            return;
        }
        let mut to = |to_self, packet| out.push(Update { to_self, packet });
        let values = data.take_changes();
        if !values.is_empty() {
            to(true, self.data(values));
        }
        let changed = attributes.take_changes();
        if !changed.is_empty() {
            to(true, self.attributes(changed));
        }
        self.head(state, out);
    }

    /// The end of an announcement: the head, if it has turned and no full placement has carried
    /// it.
    pub fn head(&mut self, state: &State, out: &mut Vec<Update>) {
        let head = pack(state.head_yaw);
        if std::mem::replace(&mut self.shown.head, head) != head {
            let turn = RotateHead {
                entity_id: VarInt(self.id),
                head_y_rot: Angle(head),
            };
            out.push(Update {
                to_self: false,
                packet: Clientbound::RotateHead(turn),
            });
        }
    }

    /// One more tick: the velocity and placement packets. False if this tick announces nothing:
    /// no push, no data `changed` and not the interval.
    pub fn movement(&mut self, state: &State, changed: bool, out: &mut Vec<Update>) -> bool {
        if state.sync_position {
            self.age = (self.age / self.interval).wrapping_add(1) * self.interval;
        }
        let tick = self.age;
        self.age = self.age.wrapping_add(1);
        if !(state.pushed || changed || tick.is_multiple_of(self.interval)) {
            return false;
        }
        let step = self
            .announced_at
            .replace(tick)
            .map(|last| tick.wrapping_sub(last) as i32)
            .filter(|_| !self.item);
        let mut to = |packet| {
            out.push(Update {
                to_self: false,
                packet,
            });
        };
        if (state.pushed || self.follows) && self.learns_velocity(state.velocity) {
            to(Clientbound::SetEntityMotion(SetEntityMotion {
                entity_id: VarInt(self.id),
                movement: lp(state.velocity),
            }));
        }
        let placement = self.plan(state, tick);
        if let Some(packet) = self.place(placement, state, step) {
            to(packet);
        }
        true
    }

    fn data(&self, values: crate::entity_data::Values) -> Clientbound<'static> {
        Clientbound::SetEntityData(SetEntityData {
            entity_id: self.id,
            values,
        })
    }

    fn attributes(
        &self,
        attributes: Vec<blazerod_protocol::play::entity::AttributeSnapshot>,
    ) -> Clientbound<'static> {
        Clientbound::UpdateAttributes(UpdateAttributes {
            entity_id: VarInt(self.id),
            attributes: List(attributes),
        })
    }

    /// Remembers the velocity if it differs enough from the one the clients have: a full stop
    /// always counts.
    fn learns_velocity(&mut self, velocity: [f64; 3]) -> bool {
        let change = distance_squared(velocity, self.shown.velocity);
        let differs = change > MIN_PUSH || (change > 0.0 && velocity == [0.0; 3]);
        if differs {
            self.shown.velocity = velocity;
        }
        differs
    }

    fn plan(&mut self, state: &State, tick: u32) -> Placement {
        self.unaligned += 1;
        if state.exact || state.on_ground != self.shown.on_ground || self.unaligned > REALIGN_AFTER
        {
            self.unaligned = 0;
            return Placement::Complete;
        }
        let shifted = distance_squared(state.position, self.shown.position) >= MIN_SHIFT;
        if self.arrow.is_some() || shifted || tick.is_multiple_of(REFRESH_TICKS) {
            // Too far for 16 bits: full, without pushing back the deadline.
            position_delta(vec3(self.shown.position), vec3(state.position))
                .filter(|&delta| !(self.precise && keeps_rounding(state, delta)))
                .map_or(Placement::Complete, Placement::Relative)
        } else if [pack(state.yaw), pack(state.pitch)] != self.shown.angles {
            Placement::Turn
        } else {
            Placement::Unchanged
        }
    }

    /// The packet of the chosen placement, and what the clients retain from it. `step`: the ticks
    /// the client takes to cover the movement, if there was an announcement before.
    fn place(
        &mut self,
        placement: Placement,
        state: &State,
        step: Option<i32>,
    ) -> Option<Clientbound<'static>> {
        let angles = [pack(state.yaw), pack(state.pitch)];
        let [y_rot, x_rot] = angles.map(Angle);
        let (entity_id, on_ground) = (self.id, state.on_ground);
        let turned = angles != self.shown.angles;
        match placement {
            Placement::Complete => {
                self.shown.position = state.position;
                self.shown.angles = angles;
                self.shown.head = pack(state.head_yaw);
                self.shown.on_ground = on_ground;
                let end = vec3(state.position);
                let path = match step {
                    Some(ticks) => PositionPath::Stepped {
                        steps: vec![(end, VarInt(ticks))],
                        start_immediately: state.pushed,
                    },
                    None => PositionPath::Linear(end),
                };
                Some(Clientbound::EntityPositionSync(EntityPositionSync {
                    entity_id: VarInt(entity_id),
                    path,
                    y_rot: state.yaw,
                    x_rot: state.pitch,
                    head_y_rot: state.head_yaw,
                    on_ground,
                }))
            }
            Placement::Relative(delta) => {
                self.shown.position = state.position;
                self.shown.angles = angles;
                let delta = match step {
                    Some(ticks) => VecDelta::Stepped {
                        start_immediately: state.pushed,
                        steps: vec![DeltaStep { ticks, delta }],
                    },
                    None => VecDelta::Linear(delta),
                };
                Some(if turned || self.arrow.is_some() {
                    Clientbound::MoveEntityPosRot(MoveEntityPosRot {
                        entity_id,
                        delta,
                        y_rot,
                        x_rot,
                        on_ground,
                    })
                } else {
                    Clientbound::MoveEntityPos(MoveEntityPos {
                        entity_id,
                        delta,
                        on_ground,
                    })
                })
            }
            Placement::Turn => {
                self.shown.angles = angles;
                Some(Clientbound::MoveEntityRot(MoveEntityRot {
                    entity_id: VarInt(entity_id),
                    on_ground,
                    y_rot,
                    x_rot,
                }))
            }
            Placement::Unchanged => None,
        }
    }
}

#[cfg(test)]
mod tests;
