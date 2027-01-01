//! Walking: where a creature strolls to (`LandRandomPos`), the way there followed node by node
//! (`PathNavigation`), and what that asks of its legs (`MoveControl`).

use blazerod_data::Block;
use blazerod_worldgen::mth;
use blazerod_worldgen::random::RandomSource;

use super::goals::{Goal, Seen};
use super::path::Gait;
use super::{Category, Mob, path};
use crate::block::{is_water_at, light_now};
use crate::body::{cell, state_at};
use crate::collision::{BlockView, Bounds, Collider, Mover};
use crate::game::{DOORS, FENCES, block_tagged};

const DEGREES: f32 = 180.0 / std::f32::consts::PI;

/// The way followed and the legs of one creature.
#[derive(Debug, Clone, Default)]
pub(crate) struct Walker {
    /// The cells to go through, and which one is next.
    pub(super) way: Vec<[i32; 3]>,
    pub(super) next: usize,
    pub(super) modifier: f64,
    /// `doStuckDetection`: ticks walked, when and where progress was last looked at.
    ticks: u32,
    checked: u32,
    checked_at: [f64; 3],
    /// Where the way was looked for to.
    target: Option<[i32; 3]>,
    /// `WallClimberNavigation.pathToPosition`: a spider walks straight on towards it once its
    /// way ends, which leads it up walls.
    beyond: Option<[i32; 3]>,
    /// The node walked to, how long the way has been waited on, and for how long at most.
    node: [i32; 3],
    timed: u32,
    waited: f64,
    limit: f64,
    /// `MoveControl`: where to go this tick, and whether a jump is going on.
    pub(super) wanted: Option<[f64; 3]>,
    jumping: bool,
    /// `zza` and `getSpeed`.
    pub(super) forward: f32,
    pub(super) speed: f32,
    /// `xxa`, and a strafe asked of this tick: forward and to the right.
    pub(super) side: f32,
    pub(super) strafe: Option<[f32; 2]>,
}

/// The least length of the ways of a villager.
const VILLAGER_PATH: f64 = 48.0;

impl Walker {
    /// The cell it leaves and the one it goes to.
    pub(super) fn going(&self) -> Option<[[i32; 3]; 2]> {
        let to = *self.way.get(self.next)?;
        let from = self.next.checked_sub(1).map_or(to, |at| self.way[at]);
        Some([from, to])
    }

    /// `Path.canReach`: whether the way ends within `close` blocks of `target`.
    pub(super) fn ends_near(&self, target: [i32; 3], close: i32) -> bool {
        let far = |end: &[i32; 3]| (0..3).map(|i| (end[i] - target[i]).abs()).sum::<i32>();
        self.way.last().is_some_and(|end| far(end) <= close)
    }

    /// The cell its way ends in.
    pub(super) fn goal(&self) -> Option<[i32; 3]> {
        self.way.last().copied()
    }

    pub(crate) fn done(&self) -> bool {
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
        // `RandomStrollGoal`, which takes water as well.
        if self.amphibious() {
            return self.random_spot(seen, [10, 7], false);
        }
        if seen.fluids.0 > 0.0 {
            return self
                .random_spot(seen, [15, 7], true)
                .or_else(|| self.random_spot(seen, [10, 7], false));
        }
        let land = self.ai.random.next_float() >= 0.001;
        self.random_spot(seen, [10, 7], land)
    }

    /// The best of ten cells drawn around which cost nothing to be in, so never water. `land`:
    /// brought up out of the ground (`LandRandomPos`), else as drawn (`DefaultRandomPos`).
    pub(super) fn random_spot<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        [across, up]: [i32; 2],
        land: bool,
    ) -> Option<[f64; 3]> {
        self.spot_away(seen, [across, up], land, None)
    }

    /// [`Self::random_spot`] which, given `threat`, takes no cell towards it.
    pub(super) fn spot_away<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        [across, up]: [i32; 2],
        land: bool,
        threat: Option<[f64; 3]>,
    ) -> Option<[f64; 3]> {
        let mut best = None;
        let mut most = f32::NEG_INFINITY;
        for _ in 0..10 {
            let random = &mut self.ai.random;
            let drawn = [across, up, across].map(|far| random.next_int_bounded(2 * far + 1) - far);
            let mut at = cell(std::array::from_fn(|a| {
                f64::from(drawn[a]) + self.position[a]
            }));
            let towards = threat.is_some_and(|[x, _, z]| {
                let [from_x, from_z] = [self.position[0] - x, self.position[2] - z];
                f64::from(drawn[0]) * from_x + f64::from(drawn[2]) * from_z < 0.0
            });
            if towards {
                continue;
            }
            let [x, y, z] = at;
            let under = state_at(seen.world, [x, y - 1, z]);
            // A stable destination: of one which swims, anything but air below.
            let stable = if self.amphibious() {
                !under.air()
            } else {
                // `StriderPathNavigation` also stops in lava.
                under.solid_render()
                    || self.is_strider() && state_at(seen.world, at).block() == Block::LAVA
            };
            if y < seen.min_y || !stable {
                continue;
            }
            if land {
                while state_at(seen.world, at).legacy_solid() {
                    at[1] += 1;
                }
            }
            // `LandRandomPos` takes no water, even one which costs nothing.
            if land && is_water_at(state_at(seen.world, at)) {
                continue;
            }
            // A rail costs nothing here: only a way refuses one.
            let kind = path::kind_at(seen.world, at);
            let swum = self.amphibious() && kind == path::Kind::Water;
            if kind != path::Kind::Rail && self.gait().malus(kind) != 0.0 && !swum {
                continue;
            }
            // `getWalkTargetValue`: an animal likes grass, then light; a monster the dark.
            let [x, y, z] = at;
            let light = f32::from(light_now(seen.world, at, self.darken)) / 15.0;
            let light = light / (4.0 - 3.0 * light) - 0.5;
            // `Strider.getWalkTargetValue`: lava, and from lava nothing else.
            let molten = state_at(seen.world, at).fluid().name().ends_with("lava");
            let worth = if self.is_strider() {
                match (molten, seen.fluids.1 > 0.0) {
                    (true, _) => 10.0,
                    (false, true) => f32::NEG_INFINITY,
                    (false, false) => 0.0,
                }
            } else if self.species.category == Category::Monster {
                -light
            } else if state_at(seen.world, [x, y - 1, z]).block() == Block::GRASS_BLOCK {
                10.0
            } else {
                light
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
    ) -> bool {
        let Seen { world, min_y, .. } = *seen;
        let climbs = self.species.climbs();
        if climbs {
            // Gone to even with no way there.
            (self.walk.beyond, self.walk.modifier) = (Some(cell(at)), modifier);
        }
        if !(self.on_ground || seen.fluids.0 > 0.0 || seen.fluids.1 > 0.0 || self.amphibious()) {
            // `canUpdatePath`: no way is looked for, and the one walked goes on, as with the
            // `moveTo` which takes an entity.
            return climbs;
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
        // A way to the same cell is kept while it is walked.
        if !self.walk.done() && self.walk.target == Some(target) {
            self.walk.modifier = modifier;
            return true;
        }
        self.walk.target = Some(target);
        let [width, height, _] = self.dimensions();
        let size = [(width / 2.0).into(), height.into()];
        let gait = self.gait();
        let afloat = gait.floats && seen.fluids.0 > 0.0;
        // One which swims starts in the water it is in, as it stands on ground.
        let on_ground = self.on_ground || gait.amphibious && seen.fluids.0 > 0.0;
        let start = path::start(world, min_y, size, self.position, on_ground, afloat);
        let (way, _) = path::find(world, collider, min_y, size, start, target, gait);
        let from = self.surface(world, seen.fluids.0);
        let walk = &mut self.walk;
        if walk.way != way {
            walk.way = way;
            walk.next = 0;
            walk.checked = walk.ticks;
            walk.checked_at = from;
        }
        // `resetTimeout`, for every way found.
        (walk.node, walk.waited, walk.limit) = ([0; 3], 0.0, 0.0);
        walk.modifier = modifier;
        climbs || !walk.way.is_empty()
    }

    /// Whether it swims up to the surface (`canFloat`, which `FloatGoal` sets).
    fn swims_up(&self) -> bool {
        let goals = self.species.goals.iter();
        goals.map(|(_, goal)| goal).any(|goal| *goal == Goal::Float)
    }

    pub(crate) fn gait(&self) -> Gait {
        Gait {
            // `setRequiredPathLength`: a villager's ways are longer than it sees.
            range: if self.villager() {
                self.follow_range().max(VILLAGER_PATH)
            } else {
                self.follow_range()
            },
            drop: self.max_fall(),
            floats: self.swims_up(),
            amphibious: self.amphibious(),
            doors: self.villager(),
            lava: self.is_strider(),
            dry: self.is_enderman(),
        }
    }

    /// `getMaxFallDistance`: three blocks, and with a target as much as its health can spare.
    pub(crate) fn max_fall(&self) -> i32 {
        if self.hunt.target.is_none() {
            return 3;
        }
        // `Creeper`: it gives all but one point.
        let spare = if self.species.kind.name() == "minecraft:creeper" {
            self.health - 1.0
        } else {
            let over = (self.health - self.max_health() * 0.33) as i32;
            (over - (3 - i32::from(self.difficulty)) * 4).max(0) as f32
        };
        (spare + 3.0).floor() as i32
    }

    /// `getTempMobPos`: the feet, at the height a way is followed from: swimming, the surface,
    /// unless it is too far up; else the nearest whole height.
    pub(super) fn surface(&self, world: &impl BlockView, water: f64) -> [f64; 3] {
        let [x, y, z] = self.position;
        if water <= 0.0 || !self.swims_up() {
            return [x, (y + 0.5).floor(), z];
        }
        let [cx, feet, cz] = cell(self.position);
        let mut top = feet;
        while wet(world, [cx, top, cz]) {
            top += 1;
            if top - feet > 16 {
                return [x, f64::from(feet), z];
            }
        }
        [x, f64::from(top), z]
    }

    /// `WallClimberNavigation.tick` without a way: straight to the block it was after, until
    /// it is within its own width of it, or above it and as close across.
    fn press_on(&mut self) {
        let Some(block) = self.walk.beyond else {
            return;
        };
        let [width, ..] = self.dimensions();
        let near = |y: f64| {
            let [x, _, z] = centre(block);
            squared(self.position, [x, y + 0.5, z]) < f64::from(width).powi(2)
        };
        let [x, y, z] = block.map(f64::from);
        let height = self.position[1];
        if near(y) || height > y && near(height.floor()) {
            self.walk.beyond = None;
        } else {
            self.walk.wanted = Some([x, y, z]);
        }
    }

    /// `Path.getEntityPosAtNode`: the middle of the cells the body takes from `node`.
    fn stand_at(&self, [x, y, z]: [i32; 3]) -> [f64; 3] {
        let middle = f64::from(path::cells_wide(f64::from(self.dimensions()[0]) / 2.0)) * 0.5;
        [f64::from(x) + middle, f64::from(y), f64::from(z) + middle]
    }

    /// `PathNavigation.tick`.
    pub(super) fn navigate<V: BlockView>(&mut self, seen: &Seen<V>) {
        self.walk.ticks = self.walk.ticks.wrapping_add(1);
        if self.walk.done() {
            self.press_on();
            return;
        }
        let afloat = seen.fluids.0 > 0.0 || seen.fluids.1 > 0.0;
        let at = self.surface(seen.world, seen.fluids.0);
        let node = self.walk.way[self.walk.next];
        if self.on_ground || afloat || self.amphibious() {
            self.follow(seen.world, at, node);
        } else {
            let above = at[1] > f64::from(node[1]);
            let over = cell(self.position);
            if above && over[0] == node[0] && over[2] == node[2] {
                self.walk.next += 1;
            }
        }
        if let Some(&node) = self.walk.way.get(self.walk.next) {
            // `getGroundY`.
            let [x, mut y, z] = self.stand_at(node);
            let under = cell([x, y, z]);
            // One which swims makes for the node itself.
            let grounded = !self.amphibious();
            if grounded && !state_at(seen.world, [under[0], under[1] - 1, under[2]]).air() {
                y = path::ground(seen.world, under);
            }
            self.walk.wanted = Some([x, y, z]);
        }
    }

    /// `followThePath`, then `doStuckDetection`.
    fn follow(&mut self, world: &impl BlockView, at: [f64; 3], node: [i32; 3]) {
        let [x, y, z] = self.position;
        let [width, height, _] = self.dimensions();
        // `maxDistanceToWaypoint`.
        let near = f64::from(if width > 0.75 {
            width / 2.0
        } else {
            0.75 - width / 2.0
        });
        let [nx, ny, nz] = centre(node);
        let reached = (x - nx).abs() < near && (z - nz).abs() < near && (y - ny).abs() < 1.0;
        // Past it already, on the way to the one after.
        let cut = self.walk.way.get(self.walk.next + 1).is_some_and(|&after| {
            let here = [nx, ny, nz];
            let [first, second] = [here, centre(after)].map(|to| squared(at, to));
            let behind: f64 = (0..3)
                .map(|a| (here[a] - at[a]) * (centre(after)[a] - at[a]))
                .sum();
            first < 4.0 && (second < first || first < 0.5) && behind < 0.0
        });
        // `canCutCorner`: never past a node beside what hurts.
        let cut = cut
            && !matches!(
                path::kind_for_body(world, node, [f64::from(width) / 2.0, height.into()], false),
                path::Kind::FireNear | path::Kind::DamagingNear
            );
        if reached || cut {
            self.walk.next += 1;
            // `advancePath` starts the watch on progress again.
            (self.walk.checked, self.walk.checked_at) = (self.walk.ticks, at);
        }
        let walk = &mut self.walk;
        // Hardly moved in five seconds: given up.
        if walk.ticks.wrapping_sub(walk.checked) > 100 {
            let speed = f64::from(walk.speed);
            let expected = if speed >= 1.0 { speed } else { speed * speed };
            if squared(at, walk.checked_at) < (expected * 25.0).powi(2) {
                walk.stop();
            }
            walk.checked = walk.ticks;
            walk.checked_at = at;
        }
        let Some(&node) = walk.way.get(walk.next) else {
            return;
        };
        // The ticks since the last look count too, those in the air among them.
        let since = walk.ticks.wrapping_sub(walk.timed);
        walk.timed = walk.ticks;
        if node == walk.node {
            walk.waited += f64::from(since);
        } else {
            walk.node = node;
            let far = squared(at, centre(node)).sqrt();
            walk.limit = if walk.speed > 0.0 {
                far / f64::from(walk.speed) * 20.0
            } else {
                0.0
            };
        }
        // The time waited is that of the whole way, not of this node alone.
        if walk.limit > 0.0 && walk.waited > walk.limit * 3.0 {
            walk.stop();
        }
    }

    /// `MoveControl.setWantedPosition`: straight at `at` for this tick, with no way looked for.
    pub(super) fn head_for(&mut self, at: [f64; 3], modifier: f64) {
        self.walk.stop();
        (self.walk.wanted, self.walk.modifier) = (Some(at), modifier);
    }

    /// `MoveControl.tick`.
    pub(super) fn steer(&mut self, world: &impl BlockView, afloat: bool) {
        if self.paddle() {
            return;
        }
        let speed = (self.walk.modifier * self.movement_speed()) as f32;
        let wanted = self.walk.wanted.take();
        // What is left of a strafe fades as `zza` does.
        self.walk.side *= 0.98;
        if let Some(asked) = self.walk.strafe.take() {
            return self.strafe(world, asked);
        }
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
            && !block_tagged(block, DOORS | FENCES);
        let width = f64::from(self.dimensions()[0]);
        if (dy > 0.6 && dx * dx + dz * dz < width.max(1.0)) || inside {
            self.control.jump = true;
            self.walk.jumping = true;
        }
    }

    /// The `STRAFE` of `MoveControl`, at a quarter of the speed. It goes straight ahead instead
    /// of stepping where there is no walking.
    fn strafe(&mut self, world: &impl BlockView, [forward, right]: [f32; 2]) {
        let speed = (0.25 * self.movement_speed()) as f32;
        let by = speed / forward.hypot(right).max(1.0);
        let turn = self.yaw * (std::f32::consts::PI / 180.0);
        let [sin, cos] = [mth::sin(turn), mth::cos(turn)];
        let [ahead, aside] = [forward * by, right * by];
        let [x, y, z] = self.position;
        // The cell vanilla looks at, which is not quite where the push goes.
        let to = [
            x + f64::from(ahead * cos - aside * sin),
            y,
            z + f64::from(aside * cos + ahead * sin),
        ];
        let [forward, right] = match path::kind_at(world, cell(to)) {
            path::Kind::Walkable => [forward, right],
            _ => [1.0, 0.0],
        };
        (self.walk.speed, self.walk.forward, self.walk.side) = (speed, forward, right);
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
