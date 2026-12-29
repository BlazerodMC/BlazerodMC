//! The shapes carved: the rooms and branching tunnels of caves (`CaveWorldCarver`),
//! the ravines (`CanyonWorldCarver`) and the ellipsoids they are made of
//! (`WorldCarver`).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::CarvingMask;
use crate::{
    mth::{cos, sin},
    provider::{Anchors, FloatProvider, HeightProvider, IntProvider},
    random::{LegacyRandom, RandomSource},
};

/// `getRange() * 2 - 1` chunks, in blocks: how far a tunnel goes at most.
const MAX_DISTANCE: i32 = 7 * 16;

/// The chunk being built, and what vertical anchors resolve against.
pub(super) struct Target {
    pub chunk: [i32; 2],
    pub anchors: Anchors,
}

impl Target {
    fn corner(&self) -> [i32; 2] {
        self.chunk.map(|c| c.wrapping_mul(16))
    }

    /// The middle of the chunk, in `x` and `z`.
    fn middle(&self) -> [f64; 2] {
        self.corner().map(|c| f64::from(c.wrapping_add(8)))
    }

    /// Whether a tunnel there, with the steps it has left, may still come to the chunk.
    fn can_reach(&self, [x, z]: [f64; 2], steps_left: i32, thickness: f32) -> bool {
        let [mid_x, mid_z] = self.middle();
        let (dx, dz) = (x - mid_x, z - mid_z);
        let remaining = f64::from(steps_left);
        let reach = thickness + 2.0 + 16.0;
        dx * dx + dz * dz - remaining * remaining <= f64::from(reach * reach)
    }

    /// `carveEllipsoid`: the blocks of the chunk in the ellipsoid, without those `skip`
    /// keeps from their offsets from the centre, in radii.
    fn ellipsoid(
        &self,
        mask: &mut CarvingMask,
        [x, y, z]: [f64; 3],
        horizontal: f64,
        vertical: f64,
        skip: impl Fn(f64, f64, f64, i32) -> bool,
    ) {
        let [mid_x, mid_z] = self.middle();
        let reach = 16.0 + horizontal * 2.0;
        if (x - mid_x).abs() > reach || (z - mid_z).abs() > reach {
            return;
        }
        // Java's `int` arithmetic wraps.
        let floor = |v: f64| v.floor() as i32;
        // The columns along one axis which may be in it, each with its distance from
        // the centre, in radii.
        let columns = |centre: f64, corner: i32| {
            let first = floor(centre - horizontal).wrapping_sub(corner);
            let last = floor(centre + horizontal).wrapping_sub(corner);
            (first.wrapping_sub(1).max(0)..=last.min(15)).map(move |local| {
                let block = f64::from(corner.wrapping_add(local));
                (local as usize, (block + 0.5 - centre) / horizontal)
            })
        };
        let [corner_x, corner_z] = self.corner();
        let highest = mask.min_y + mask.height as i32 - 1;
        // The blocks above `under`, up to `top`.
        let under = floor(y - vertical).wrapping_sub(1).max(mask.min_y);
        let top = floor(y + vertical).wrapping_add(1).min(highest);
        for (local_x, xd) in columns(x, corner_x) {
            for (local_z, zd) in columns(z, corner_z) {
                // Not `<`: a radius of 0 gives NaN, which goes on.
                if xd * xd + zd * zd >= 1.0 {
                    continue;
                }
                for block_y in (under.saturating_add(1)..=top).rev() {
                    let yd = (f64::from(block_y) - 0.5 - y) / vertical;
                    if !skip(xd, yd, zd, block_y) {
                        mask.carve(local_x, block_y, local_z);
                    }
                }
            }
        }
    }
}

/// A position in the source chunk of a carver.
fn within(random: &mut impl RandomSource, chunk: i32) -> f64 {
    f64::from(
        chunk
            .wrapping_mul(16)
            .wrapping_add(random.next_int_bounded(16)),
    )
}

/// Where a tunnel is and where it heads.
#[derive(Clone, Copy)]
struct Heading {
    position: [f64; 3],
    horizontal: f32,
    vertical: f32,
}

/// The changes of direction of a tunnel.
#[derive(Default)]
struct Turn {
    vertical: f32,
    horizontal: f32,
}

impl Heading {
    /// One block further, then turns: `flatten` brings the slope back to level, `bend`
    /// is how much of the turn is taken and `keep` how much of it stays.
    fn step(
        &mut self,
        random: &mut impl RandomSource,
        turn: &mut Turn,
        flatten: f32,
        bend: f32,
        keep: [f32; 2],
    ) {
        let level = cos(self.vertical);
        self.position[0] += f64::from(cos(self.horizontal) * level);
        self.position[1] += f64::from(sin(self.vertical));
        self.position[2] += f64::from(sin(self.horizontal) * level);
        self.vertical *= flatten;
        self.vertical += turn.vertical * bend;
        self.horizontal += turn.horizontal * bend;
        turn.vertical *= keep[0];
        turn.horizontal *= keep[1];
        for (speed, strength) in [(&mut turn.vertical, 2.0), (&mut turn.horizontal, 4.0)] {
            let first = random.next_float();
            let spread = first - random.next_float();
            *speed += spread * random.next_float() * strength;
        }
    }
}

/// The horizontal radius of a tunnel `step` blocks into its `length`.
fn radius(thickness: f32, step: i32, length: i32) -> f64 {
    1.5 + f64::from(sin(step as f32 * PI / length as f32) * thickness)
}

#[derive(Debug)]
pub(super) struct Cave {
    pub y: HeightProvider,
    pub count: IntProvider,
    pub thickness: FloatProvider,
    pub weird_thickness_bias: bool,
    pub floor_level: FloatProvider,
    pub room_vertical_radius: FloatProvider,
    pub horizontal_radius: FloatProvider,
    pub vertical_radius: FloatProvider,
    pub start_vertical_radius: FloatProvider,
}

/// What the tunnels of one cave share.
struct Tunnels<'a> {
    target: &'a Target,
    horizontal: f64,
    vertical: f64,
    floor_level: f64,
    length: i32,
}

impl Cave {
    pub fn carve(
        &self,
        random: &mut impl RandomSource,
        target: &Target,
        source: [i32; 2],
        mask: &mut CarvingMask,
    ) {
        for _ in 0..self.count.sample(random) {
            let x = within(random, source[0]);
            let y = f64::from(self.y.sample(random));
            let z = within(random, source[1]);
            let horizontal = f64::from(self.horizontal_radius.sample(random));
            let vertical = f64::from(self.vertical_radius.sample(random));
            let start_vertical = f64::from(self.start_vertical_radius.sample(random));
            let floor_level = f64::from(self.floor_level.sample(random));
            let mut tunnels = 1;
            if random.next_int_bounded(4) == 0 {
                let y_scale = f64::from(self.room_vertical_radius.sample(random));
                let thickness = 1.0 + random.next_float() * 6.0;
                // The room is an ellipsoid one block east of the start.
                let wide = 1.5 + f64::from(sin(FRAC_PI_2) * thickness);
                let skip = |x, y, z, _| skip(x, y, z, floor_level);
                target.ellipsoid(mask, [x + 1.0, y, z], wide, wide * y_scale, skip);
                tunnels += random.next_int_bounded(4);
            }
            for _ in 0..tunnels {
                let heading = Heading {
                    position: [x, y, z],
                    horizontal: random.next_float() * TAU,
                    vertical: (random.next_float() - 0.5) / 4.0,
                };
                let thickness = self.thickness(random);
                let length = MAX_DISTANCE - random.next_int_bounded(MAX_DISTANCE / 4);
                let tunnels = Tunnels {
                    target,
                    horizontal,
                    vertical,
                    floor_level,
                    length,
                };
                let seed = random.next_long();
                tunnels.carve(mask, seed, heading, thickness, 0, start_vertical);
            }
        }
    }

    fn thickness(&self, random: &mut impl RandomSource) -> f32 {
        let thickness = self.thickness.sample(random);
        if self.weird_thickness_bias && random.next_int_bounded(10) == 0 {
            let first = random.next_float();
            thickness * (first * random.next_float() * 3.0 + 1.0)
        } else {
            thickness
        }
    }
}

/// Whether the block is outside the room or the tunnel, or under its floor.
fn skip(xd: f64, yd: f64, zd: f64, floor_level: f64) -> bool {
    yd <= floor_level || xd * xd + yd * yd + zd * zd >= 1.0
}

impl Tunnels<'_> {
    /// `createTunnel`: from `first` steps along, with a generator of its own. A thick
    /// tunnel ends in two thinner ones.
    fn carve(
        &self,
        mask: &mut CarvingMask,
        seed: i64,
        mut heading: Heading,
        thickness: f32,
        first: i32,
        y_scale: f64,
    ) {
        let mut random = LegacyRandom::new(seed);
        let length = self.length;
        let split = random.next_int_bounded(length / 2) + length / 4;
        let steep = random.next_int_bounded(6) == 0;
        let flatten = if steep { 0.92 } else { 0.7 };
        let mut turn = Turn::default();
        for step in first..length {
            let wide = radius(thickness, step, length);
            let high = wide * y_scale;
            heading.step(&mut random, &mut turn, flatten, 0.1, [0.9, 0.75]);
            if step == split && thickness > 1.0 {
                for side in [-FRAC_PI_2, FRAC_PI_2] {
                    let seed = random.next_long();
                    let thinner = random.next_float() * 0.5 + 0.5;
                    let branch = Heading {
                        position: heading.position,
                        horizontal: heading.horizontal + side,
                        vertical: heading.vertical / 3.0,
                    };
                    self.carve(mask, seed, branch, thinner, step, 1.0);
                }
                return;
            }
            if random.next_int_bounded(4) != 0 {
                let [x, _, z] = heading.position;
                if !self.target.can_reach([x, z], length - step, thickness) {
                    return;
                }
                let floor = self.floor_level;
                self.target.ellipsoid(
                    mask,
                    heading.position,
                    wide * self.horizontal,
                    high * self.vertical,
                    |x, y, z, _| skip(x, y, z, floor),
                );
            }
        }
    }
}

#[derive(Debug)]
pub(super) struct Canyon {
    pub y: HeightProvider,
    pub vertical_rotation: FloatProvider,
    pub distance_factor: FloatProvider,
    pub thickness: FloatProvider,
    pub width_smoothness: i32,
    pub horizontal_radius: FloatProvider,
    pub vertical_radius_default: f32,
    pub vertical_radius_center: f32,
    pub y_scale: FloatProvider,
}

impl Canyon {
    pub fn carve(
        &self,
        random: &mut impl RandomSource,
        target: &Target,
        source: [i32; 2],
        mask: &mut CarvingMask,
    ) {
        let x = within(random, source[0]);
        let y = f64::from(self.y.sample(random));
        let z = within(random, source[1]);
        let mut heading = Heading {
            position: [x, y, z],
            horizontal: random.next_float() * TAU,
            vertical: self.vertical_rotation.sample(random),
        };
        let y_scale = f64::from(self.y_scale.sample(random));
        let thickness = self.thickness.sample(random);
        let length = (MAX_DISTANCE as f32 * self.distance_factor.sample(random)) as i32;
        // The ravine draws from a generator of its own.
        let seed = random.next_long();
        let mut random = LegacyRandom::new(seed);
        let widths = self.widths(&mut random, target.anchors.height);
        let mut turn = Turn::default();
        for step in 0..length {
            let wide = radius(thickness, step, length);
            let high = wide * y_scale;
            let wide = wide * f64::from(self.horizontal_radius.sample(&mut random));
            // Thickest halfway, for the part of it `vertical_radius_center` gives.
            let halfway = 1.0 - (0.5 - step as f32 / length as f32).abs() * 2.0;
            let factor = self.vertical_radius_default + self.vertical_radius_center * halfway;
            let jitter = random.next_float() * (1.0 - 0.75) + 0.75;
            let high = f64::from(factor) * high * f64::from(jitter);
            heading.step(&mut random, &mut turn, 0.7, 0.05, [0.8, 0.5]);
            if random.next_int_bounded(4) != 0 {
                let [x, _, z] = heading.position;
                if !target.can_reach([x, z], length - step, thickness) {
                    return;
                }
                // Narrower at some heights than at others: the walls have ledges.
                let bottom = target.anchors.min_y;
                target.ellipsoid(mask, heading.position, wide, high, |xd, yd, zd, y| {
                    // The mask starts above the bottom, and ends under the top.
                    let width = widths[(y - bottom - 1) as usize];
                    (xd * xd + zd * zd) * f64::from(width) + yd * yd / 6.0 >= 1.0
                });
            }
        }
    }

    /// The narrowing of each of the `height` layers, the same over a few of them.
    fn widths(&self, random: &mut impl RandomSource, height: i32) -> Vec<f32> {
        let mut width = 1.0;
        let widths = (0..height).map(|layer| {
            if layer == 0 || random.next_int_bounded(self.width_smoothness) == 0 {
                let first = random.next_float();
                width = 1.0 + first * random.next_float();
            }
            width * width
        });
        widths.collect()
    }
}
