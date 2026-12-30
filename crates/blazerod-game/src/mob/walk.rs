//! Walking: where a creature strolls to (`LandRandomPos`), the way there followed node by node
//! (`PathNavigation`), and what that asks of its legs (`MoveControl`).

use blazerod_data::Block;
use blazerod_worldgen::mth;
use blazerod_worldgen::random::RandomSource;

use super::goals::Seen;
use super::{Mob, path, tagged};
use crate::body::{cell, state_at};
use crate::collision::{BlockView, Bounds, Collider, Mover};

const DEGREES: f32 = 180.0 / std::f32::consts::PI;
/// How far a node may be and count as reached, for a cow 0.9 wide.
const NEAR: f64 = 0.45;

/// The way followed and the legs of one creature.
#[derive(Debug, Clone, Default)]
pub(crate) struct Walker {
    /// The cells to go through, and which one is next.
    pub(super) way: Vec<[i32; 3]>,
    pub(super) next: usize,
    modifier: f64,
    /// `doStuckDetection`: ticks walked, when and where progress was last looked at.
    ticks: u32,
    checked: u32,
    checked_at: [f64; 3],
    /// The node walked to, for how long and for how long at most.
    node: [i32; 3],
    waited: f64,
    limit: f64,
    /// `MoveControl`: where to go this tick, and whether a jump is going on.
    wanted: Option<[f64; 3]>,
    jumping: bool,
    /// `zza` and `getSpeed`.
    pub(super) forward: f32,
    pub(super) speed: f32,
}

impl Walker {
    pub(super) fn done(&self) -> bool {
        self.next >= self.way.len()
    }

    pub(super) fn stop(&mut self) {
        self.way.clear();
        self.next = 0;
    }
}

fn centre([x, y, z]: [i32; 3]) -> [f64; 3] {
    [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]
}

fn squared(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

fn wet(world: &impl BlockView, at: [i32; 3]) -> bool {
    state_at(world, at).fluid().name().ends_with("water")
}

impl Mob {
    /// `WaterAvoidingRandomStrollGoal.getPosition`: somewhere to stroll to.
    pub(super) fn wander<V: BlockView>(&mut self, seen: &Seen<V>) -> Option<[f64; 3]> {
        if seen.fluids.0 > 0.0 {
            return self
                .random_spot(seen, [15, 7], true)
                .or_else(|| self.random_spot(seen, [10, 7], false));
        }
        let land = self.ai.random.next_float() >= 0.001;
        self.random_spot(seen, [10, 7], land)
    }

    /// The best of ten cells drawn around. `land`: out of the ground and out of water
    /// (`LandRandomPos`), else as drawn (`DefaultRandomPos`).
    fn random_spot<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        [across, up]: [i32; 2],
        land: bool,
    ) -> Option<[f64; 3]> {
        let mut best = None;
        let mut most = f32::NEG_INFINITY;
        for _ in 0..10 {
            let random = &mut self.ai.random;
            let drawn = [across, up, across].map(|far| random.next_int_bounded(2 * far + 1) - far);
            let mut at = cell(std::array::from_fn(|a| {
                f64::from(drawn[a]) + self.position[a]
            }));
            let [x, y, z] = at;
            if y < seen.min_y || !state_at(seen.world, [x, y - 1, z]).solid_render() {
                continue;
            }
            if land {
                while state_at(seen.world, at).legacy_solid() {
                    at[1] += 1;
                }
                if wet(seen.world, at) {
                    continue;
                }
            }
            if path::kind_at(seen.world, at).malus() != 0.0 {
                continue;
            }
            // `Animal.getWalkTargetValue`: grass, then light.
            let [x, y, z] = at;
            let worth = if state_at(seen.world, [x, y - 1, z]).block() == Block::GRASS_BLOCK {
                10.0
            } else {
                let light = f32::from(seen.world.brightness(x, y, z)) / 15.0;
                light / (4.0 - 3.0 * light) - 0.5
            };
            if worth > most {
                most = worth;
                best = Some(centre(at));
            }
        }
        best
    }

    /// `moveTo`: a way to `at`, walked at `modifier` times the speed.
    pub(super) fn walk_to<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        at: [f64; 3],
        modifier: f64,
    ) {
        let Seen { world, min_y, .. } = *seen;
        if !(self.on_ground || seen.fluids.0 > 0.0 || seen.fluids.1 > 0.0) {
            return;
        }
        // `findSurfacePosition`: down from the air, up out of a block.
        let mut target = cell(at);
        let air = |at: [i32; 3]| state_at(world, at).air();
        while target[1] > min_y && air(target) {
            target[1] -= 1;
        }
        target[1] += i32::from(target[1] != cell(at)[1] || air([target[0], target[1], target[2]]));
        while state_at(world, target).legacy_solid() {
            target[1] += 1;
        }
        let start = self.first_cell(world);
        let height = self.species.size[usize::from(self.baby())][1];
        let half = self.species.size[usize::from(self.baby())][0] / 2.0;
        let size = [half.into(), height.into()];
        let way = path::find(world, collider, min_y, size, start, target);
        let walk = &mut self.walk;
        if walk.way != way {
            walk.way = way;
            walk.next = 0;
            walk.checked = walk.ticks;
            walk.checked_at = self.body.position;
            walk.node = [0; 3];
        }
        walk.modifier = modifier;
    }

    /// `getStart`: the cell the way begins in.
    fn first_cell(&self, world: &impl BlockView) -> [i32; 3] {
        let [x, y, z] = self.position;
        let [cx, mut cy, cz] = cell(self.position);
        if wet(world, [cx, cy, cz]) {
            while wet(world, [cx, cy + 1, cz]) {
                cy += 1;
            }
        } else if self.on_ground {
            cy = (y + 0.5).floor() as i32;
        } else {
            while state_at(world, [cx, cy - 1, cz]).air() && f64::from(cy) > y - 16.0 {
                cy -= 1;
            }
        }
        // Over an edge, a corner of the box may stand where its middle does not.
        let may = |at: [i32; 3]| {
            let kind = path::kind_at(world, at);
            kind != path::Kind::Open && kind.malus() >= 0.0
        };
        let half = f64::from(self.species.size[usize::from(self.baby())][0] / 2.0);
        let corners = [[-half, -half], [-half, half], [half, -half], [half, half]];
        std::iter::once([cx, cy, cz])
            .chain(corners.map(|[dx, dz]| cell([x + dx, f64::from(cy), z + dz])))
            .find(|&at| may(at))
            .unwrap_or([cx, cy, cz])
    }

    /// `PathNavigation.tick`.
    pub(super) fn navigate<V: BlockView>(&mut self, seen: &Seen<V>) {
        self.walk.ticks = self.walk.ticks.wrapping_add(1);
        if self.walk.done() {
            return;
        }
        let [x, mut y, z] = self.position;
        let afloat = seen.fluids.0 > 0.0 || seen.fluids.1 > 0.0;
        // `getSurfaceY`: swimming, the surface; else the nearest floor.
        if seen.fluids.0 > 0.0 {
            let [cx, mut top, cz] = cell(self.position);
            while wet(seen.world, [cx, top, cz]) && f64::from(top) < y + 16.0 {
                top += 1;
            }
            y = f64::from(top);
        } else {
            y = (y + 0.5).floor();
        }
        let at = [x, y, z];
        let node = self.walk.way[self.walk.next];
        if self.on_ground || afloat {
            self.follow(at, node);
        } else {
            let above = self.position[1] > f64::from(node[1]);
            let over = cell(self.position);
            if above && over[0] == node[0] && over[2] == node[2] {
                self.walk.next += 1;
            }
        }
        if let Some(&node) = self.walk.way.get(self.walk.next) {
            // `getGroundY`.
            let [x, mut y, z] = centre(node);
            if !state_at(seen.world, [node[0], node[1] - 1, node[2]]).air() {
                y = path::ground(seen.world, node);
            }
            self.walk.wanted = Some([x, y, z]);
        }
    }

    /// `followThePath`, then `doStuckDetection`.
    fn follow(&mut self, at: [f64; 3], node: [i32; 3]) {
        let [x, y, z] = self.position;
        let [nx, ny, nz] = centre(node);
        let reached = (x - nx).abs() < NEAR && (z - nz).abs() < NEAR && (y - ny).abs() < 1.0;
        // Past it already, on the way to the one after.
        let cut = self.walk.way.get(self.walk.next + 1).is_some_and(|&after| {
            let here = [nx, ny, nz];
            let [first, second] = [here, centre(after)].map(|to| squared(at, to));
            let behind: f64 = (0..3)
                .map(|a| (here[a] - at[a]) * (centre(after)[a] - at[a]))
                .sum();
            first < 4.0 && (second < first || first < 0.5) && behind < 0.0
        });
        if reached || cut {
            self.walk.next += 1;
        }
        let position = self.position;
        let walk = &mut self.walk;
        // Hardly moved in five seconds: given up.
        if walk.ticks.wrapping_sub(walk.checked) > 100 {
            let speed = f64::from(walk.speed);
            let expected = if speed >= 1.0 { speed } else { speed * speed };
            if squared(position, walk.checked_at) < (expected * 25.0).powi(2) {
                walk.stop();
            }
            walk.checked = walk.ticks;
            walk.checked_at = position;
        }
        let Some(&node) = walk.way.get(walk.next) else {
            return;
        };
        if node == walk.node {
            walk.waited += 1.0;
        } else {
            walk.node = node;
            walk.waited = 0.0;
            let far = squared(position, centre(node)).sqrt();
            walk.limit = if walk.speed > 0.0 {
                far / f64::from(walk.speed) * 20.0
            } else {
                0.0
            };
        }
        if walk.limit > 0.0 && walk.waited > walk.limit * 3.0 {
            walk.stop();
        }
    }

    /// `MoveControl.tick`.
    pub(super) fn steer(&mut self, world: &impl BlockView, afloat: bool) {
        let speed = (self.walk.modifier * self.species.speed) as f32;
        let wanted = self.walk.wanted.take();
        // A jump once started goes on until it lands, wherever the way says to go.
        if self.walk.jumping {
            (self.walk.speed, self.walk.forward) = (speed, speed);
            self.walk.jumping = !(self.on_ground || afloat);
            return;
        }
        let Some(wanted) = wanted else {
            self.walk.forward = 0.0;
            return;
        };
        let [dx, dy, dz]: [f64; 3] = std::array::from_fn(|a| wanted[a] - self.position[a]);
        if dx * dx + dy * dy + dz * dz < f64::from(2.500_000_3e-7_f32) {
            self.walk.forward = 0.0;
            return;
        }
        let toward = (mth::atan2(dz, dx) as f32) * DEGREES - 90.0;
        // `rotlerp`, by a quarter turn at most.
        let turned = (self.yaw + super::control::wrap(toward - self.yaw).clamp(-90.0, 90.0))
            .rem_euclid(360.0);
        self.yaw = turned;
        (self.walk.speed, self.walk.forward) = (speed, speed);
        // A step too high for the legs, or a slab or the like stood in.
        let feet = cell(self.position);
        let state = state_at(world, feet);
        let top = state.collision_shape().iter().map(|shape| shape[4]);
        let top = top.fold(0.0, f64::max);
        let block = state.block();
        let inside = top > 0.0
            && self.position[1] < top + f64::from(feet[1])
            && !tagged(block, "minecraft:doors")
            && !tagged(block, "minecraft:fences");
        if (dy > 0.6 && dx * dx + dz * dz < 1.0) || inside {
            self.control.jump = true;
            self.walk.jumping = true;
        }
    }

    /// `jumpOutOfFluid`: over the bank which was walked into.
    pub(super) fn leave_fluid(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        from: f64,
    ) {
        if !(self.control.jumping && self.horizontal_collision) {
            return;
        }
        let [x, y, z] = self.velocity;
        let by = [x, y + f64::from(0.6_f32) - self.position[1] + from, z];
        let bounds = self.body.bounds();
        let moved = Bounds {
            min: std::array::from_fn(|a| bounds.min[a] + by[a]),
            max: std::array::from_fn(|a| bounds.max[a] + by[a]),
        };
        let mover = Mover {
            bottom: moved.min[1],
            sneaking: false,
            snowshoes: false,
            fall_distance: 0.0,
        };
        let (low, high) = (cell(moved.min), cell(moved.max));
        let dry = (low[0]..=high[0]).all(|x| {
            (low[1]..=high[1])
                .all(|y| (low[2]..=high[2]).all(|z| state_at(world, [x, y, z]).fluid_amount() == 0))
        });
        if dry && !collider.touches(world, mover, moved) {
            self.body.velocity = [x, f64::from(0.3_f32), z];
        }
    }
}

#[cfg(test)]
mod tests;
