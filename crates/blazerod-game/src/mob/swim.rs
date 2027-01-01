//! What a creature of land and water does of its own in water (`Drowned`): to the water by
//! day, up and ashore by night, and swimming at whom it is after.

use std::f64::consts::PI;

use blazerod_data::Block;
use blazerod_worldgen::mth;
use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::goals::{Seen, squared};
use crate::block::{is_water_at, light_now};
use crate::body::{cell, state_at};
use crate::collision::{BlockView, Collider};

/// The tries at a block of water, and how far around it is looked for.
const WATER_TRIES: usize = 10;
/// How far out, and how far up and down, a bank is looked for (`MoveToBlockGoal`).
const ACROSS: i32 = 8;
const UP_DOWN: i32 = 2;

#[derive(Debug, Clone, Default)]
pub(crate) struct Swim {
    /// `searchingForLand`: it is on its way up.
    searching: bool,
    /// Whether whom it is after is in water, and is higher than it is.
    wet_target: bool,
    higher_target: bool,
    /// The askings before the bank is looked for again.
    next_look: i32,
    bank: [i32; 3],
    /// `tryTicks` and `maxStayTicks`.
    tries: i32,
    stay: i32,
    stuck: bool,
}

fn wet(world: &impl BlockView, at: [i32; 3]) -> bool {
    is_water_at(state_at(world, at))
}

/// `DrownedGoToBeachGoal.isValidTarget`: ground with two cells of air above.
fn bank(world: &impl BlockView, [x, y, z]: [i32; 3]) -> bool {
    let air = |dy| state_at(world, [x, y + dy, z]).block() == Block::AIR;
    air(1) && air(2) && state_at(world, [x, y, z]).solid_render()
}

impl Mob {
    /// Whether it goes about in water as on land.
    pub(crate) fn amphibious(&self) -> bool {
        self.species.amphibious()
    }

    /// `wantsToSwim`.
    pub(super) fn wants_to_swim(&self) -> bool {
        self.amphibious() && (self.swim.searching || self.swim.wet_target)
    }

    /// Notes where its target is, for its legs and its flags.
    pub(super) fn watch_target<V: BlockView>(&mut self, seen: &Seen<V>) {
        if !self.amphibious() {
            return;
        }
        let target = self.target_of(seen);
        (self.swim.wet_target, self.swim.higher_target) = target.map_or((false, false), |one| {
            let feet = cell(one.position);
            (wet(seen.world, feet), one.position[1] > self.position[1])
        });
    }

    /// `updateSwimming`: the pose of one which swims under water.
    pub(crate) fn swimming(&self) -> bool {
        self.under_water && self.wants_to_swim() && !self.no_ai
    }

    /// `DrownedMoveControl.tick` in water, when it means to swim; whether it did.
    pub(super) fn paddle(&mut self) -> bool {
        if !(self.wants_to_swim() && self.in_water) {
            // On its way down it sinks faster than a walker.
            if self.amphibious() && !self.on_ground {
                self.body.velocity[1] -= 0.008;
            }
            return false;
        }
        if self.swim.higher_target || self.swim.searching {
            self.body.velocity[1] += 0.002;
        }
        let wanted = self.walk.wanted.take().filter(|_| !self.walk.done());
        let Some(wanted) = wanted else {
            (self.walk.speed, self.walk.forward) = (0.0, 0.0);
            return true;
        };
        let [dx, dy, dz]: [f64; 3] = std::array::from_fn(|a| wanted[a] - self.position[a]);
        let far = (dx * dx + dy * dy + dz * dz).sqrt();
        let rise = if far > 0.0 { dy / far } else { 0.0 };
        let toward = (mth::atan2(dz, dx) * 180.0 / PI) as f32 - 90.0;
        let turn = super::control::wrap(toward - self.yaw).clamp(-90.0, 90.0);
        self.yaw = (self.yaw + turn).rem_euclid(360.0);
        self.control.body_yaw = self.yaw;
        let full = (self.walk.modifier * self.movement_speed()) as f32;
        let speed = self.walk.speed + 0.125 * (full - self.walk.speed);
        (self.walk.speed, self.walk.forward) = (speed, speed);
        let speed = f64::from(speed);
        let velocity = &mut self.body.velocity;
        velocity[0] += speed * dx * 0.005;
        velocity[1] += speed * rise * 0.1;
        velocity[2] += speed * dz * 0.005;
        true
    }

    /// `DrownedGoToWaterGoal.canUse`: by day and dry, a block of water drawn near it.
    pub(super) fn looks_for_water<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        if self.darken >= 4 || self.in_water {
            return false;
        }
        let [x, y, z] = cell(self.position);
        for _ in 0..WATER_TRIES {
            let random = &mut self.ai.random;
            let dx = random.next_int_bounded(20) - 10;
            let dy = 2 - random.next_int_bounded(8);
            let dz = random.next_int_bounded(20) - 10;
            let at = [x + dx, y + dy, z + dz];
            if state_at(seen.world, at).block() == Block::WATER {
                self.ai.spot = [
                    f64::from(at[0]) + 0.5,
                    f64::from(at[1]),
                    f64::from(at[2]) + 0.5,
                ];
                return true;
            }
        }
        false
    }

    /// `DrownedGoToBeachGoal.canUse`: now and then, by night, from near the top of the water.
    pub(super) fn looks_for_bank<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        if self.swim.next_look > 0 {
            self.swim.next_look -= 1;
            return false;
        }
        // Counted in askings, one every other tick.
        self.swim.next_look = (200 + self.ai.random.next_int_bounded(200) + 1) / 2;
        let Some(found) = self.nearest_bank(seen) else {
            return false;
        };
        self.swim.bank = found;
        self.darken >= 4 && self.in_water && self.position[1] >= f64::from(self.sea_level - 3)
    }

    /// `findNearestBlock`: level by level, ring by ring.
    fn nearest_bank<V: BlockView>(&self, seen: &Seen<V>) -> Option<[i32; 3]> {
        let [mx, my, mz] = cell(self.position);
        let next = |v: i32| if v > 0 { -v } else { 1 - v };
        let mut y = 0;
        while y <= UP_DOWN {
            for r in 0..ACROSS {
                let mut x = 0;
                while x <= r {
                    let mut z = if x < r && x > -r { r } else { 0 };
                    while z <= r {
                        let at = [mx + x, my + y - 1, mz + z];
                        if bank(seen.world, at) {
                            return Some(at);
                        }
                        z = next(z);
                    }
                    x = next(x);
                }
            }
            y = next(y);
        }
        None
    }

    pub(super) fn goes_on_to_bank<V: BlockView>(&self, seen: &Seen<V>) -> bool {
        let tries = self.swim.tries;
        tries >= -self.swim.stay && tries <= 1200 && bank(seen.world, self.swim.bank)
    }

    /// The place on the bank it walks to.
    fn ashore(&self) -> [f64; 3] {
        let [x, y, z] = self.swim.bank.map(f64::from);
        [x + 0.5, y + 1.0, z + 0.5]
    }

    pub(super) fn start_to_bank<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        modifier: f64,
    ) {
        self.swim.searching = false;
        self.walk_to(seen, collider, self.ashore(), modifier);
        self.swim.tries = 0;
        let random = &mut self.ai.random;
        let most = random.next_int_bounded(1200) + 1200;
        self.swim.stay = random.next_int_bounded(most) + 1200;
    }

    pub(super) fn go_on_to_bank<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        modifier: f64,
    ) {
        let at = self.ashore();
        if squared([at[0], at[1] + 0.5, at[2]], self.position) < 1.0 {
            self.swim.tries -= 1;
            return;
        }
        self.swim.tries += 1;
        if self.swim.tries % 40 == 0 {
            self.walk_to(seen, collider, at, modifier);
        }
    }

    /// `DrownedSwimUpGoal.canUse`: by night, well under the sea.
    pub(super) fn may_swim_up(&self) -> bool {
        self.darken >= 4 && self.in_water && self.position[1] < f64::from(self.sea_level - 2)
    }

    pub(super) fn goes_on_up(&self) -> bool {
        self.may_swim_up() && !self.swim.stuck
    }

    pub(super) fn set_searching(&mut self, searching: bool) {
        (self.swim.searching, self.swim.stuck) = (searching, false);
    }

    /// `DrownedSwimUpGoal.tick`: another stretch upwards when the last is nearly walked.
    pub(super) fn go_on_up<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        modifier: f64,
    ) {
        let close = self.walk.goal().is_some_and(|at| {
            let [x, y, z] = at.map(f64::from);
            squared(self.position, [x, y, z]) < 4.0
        });
        if self.position[1] >= f64::from(self.sea_level - 1) || !(self.walk.done() || close) {
            return;
        }
        let Some(at) = self.spot_upwards(seen) else {
            self.swim.stuck = true;
            return;
        };
        self.walk_to(seen, collider, at, modifier);
    }

    /// `DefaultRandomPos.getPosTowards`, towards straight above: 4 across, 8 up or down,
    /// within a quarter turn of the way there.
    fn spot_upwards<V: BlockView>(&mut self, seen: &Seen<V>) -> Option<[f64; 3]> {
        let mut best = None;
        let mut most = f32::NEG_INFINITY;
        for _ in 0..10 {
            let random = &mut self.ai.random;
            let yaw = -(PI / 2.0) + f64::from(2.0 * random.next_float() - 1.0) * PI / 2.0;
            let far = random.next_double().sqrt() * std::f64::consts::SQRT_2 * 4.0;
            let [x, z] = [-far * yaw.sin(), far * yaw.cos()];
            if x.abs() > 4.0 || z.abs() > 4.0 {
                continue;
            }
            let y = random.next_int_bounded(17) - 8;
            let [px, py, pz] = self.position;
            let at = cell([px + x.floor(), py + f64::from(y), pz + z.floor()]);
            let below = state_at(seen.world, [at[0], at[1] - 1, at[2]]);
            let free = wet(seen.world, at) || self.stands_in(seen, at);
            if below.block() == Block::AIR || !free {
                continue;
            }
            let light = f32::from(light_now(seen.world, at, self.darken)) / 15.0;
            let worth = 0.5 - light / (4.0 - 3.0 * light);
            if worth > most {
                most = worth;
                let [x, y, z] = at.map(f64::from);
                best = Some([x + 0.5, y, z + 0.5]);
            }
        }
        best
    }

    fn stands_in<V: BlockView>(&self, seen: &Seen<V>, at: [i32; 3]) -> bool {
        super::path::kind_at(seen.world, at).malus() == 0.0
    }
}
