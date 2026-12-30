//! `iceberg` and `blue_ice`: a body of ice which stands in the sea and reaches below it,
//! and the veins of blue ice which grow under packed ice.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{Level, predicate, step, survival};
use crate::{density::LoadError, random::RandomSource, region::Region};

const DOWN: usize = 0;
const UP: usize = 1;

#[derive(Debug)]
pub struct Iceberg {
    ice: BlockState,
    sea_level: i32,
}

/// What is drawn once for a whole iceberg.
struct Shape {
    centre: [i32; 3],
    /// Whether it is long and narrow instead of round.
    oval: bool,
    /// The half axes of the oval, and the way it lies.
    long: i32,
    narrow: i32,
    angle: f64,
    width: i32,
    above: i32,
    below: i32,
    snowy: bool,
}

/// One block of the columns of a layer, seen from the centre.
#[derive(Clone, Copy)]
struct Spot {
    x: i32,
    y: i32,
    z: i32,
    radius: i32,
}

impl Shape {
    fn draw(random: &mut impl RandomSource, centre: [i32; 3]) -> Self {
        let snowy = random.next_double() > 0.7;
        let angle = random.next_double() * 2.0 * std::f64::consts::PI;
        let long = 11 - random.next_int_bounded(5);
        let narrow = 3 + random.next_int_bounded(3);
        let oval = random.next_double() > 0.7;
        let mut above = if oval {
            random.next_int_bounded(6) + 6
        } else {
            random.next_int_bounded(15) + 3
        };
        if !oval && random.next_double() > 0.9 {
            above += random.next_int_bounded(19) + 7;
        }
        let below = (above + random.next_int_bounded(11)).min(18);
        let wider = above + random.next_int_bounded(7);
        let width = (wider - random.next_int_bounded(5)).min(11);
        Self {
            centre,
            oval,
            long,
            narrow,
            angle,
            width,
            above,
            below,
            snowy,
        }
    }

    /// How far the layers are gone over, to each side.
    fn reach(&self) -> i32 {
        if self.oval { self.long } else { 11 }
    }

    fn at(&self, [x, y, z]: [i32; 3]) -> [i32; 3] {
        let [cx, cy, cz] = self.centre;
        [cx.wrapping_add(x), cy.wrapping_add(y), cz.wrapping_add(z)]
    }
}

/// Half of `width`, what is left of it rounded up.
fn radius_of(share: f32, width: i32) -> i32 {
    (share * width as f32 / 2.0).ceil() as i32
}

fn square(y: i32) -> f32 {
    (y * y) as f32
}

/// The radius of a round iceberg `y` blocks over the sea: a blunt top, or a thin spire
/// if it is tall.
fn round_radius(random: &mut impl RandomSource, y: i32, height: i32, width: i32) -> i32 {
    let taper = 3.5 - random.next_float();
    let mut share = 1.0 - square(y) / (height as f32 * taper);
    if height > 15 + random.next_int_bounded(5) {
        let low = y < 3 + random.next_int_bounded(6);
        let y = if low { y / 2 } else { y };
        share = 1.0 - y as f32 / (height as f32 * taper * 0.4);
    }
    radius_of(share, width)
}

/// The radius of the part under the sea, and of the hole cut into it.
fn steep_radius(random: &mut impl RandomSource, depth: i32, height: i32, width: i32) -> i32 {
    let taper = 1.0 + random.next_float() / 2.0;
    radius_of(1.0 - depth as f32 / (height as f32 * taper), width)
}

/// Under 0 inside the oval of half axes `a` and `c` turned by `angle`.
fn inside_oval([x, z]: [i32; 2], a: i32, c: i32, angle: f64) -> f64 {
    let [x, z] = [f64::from(x), f64::from(z)];
    let [cos, sin] = [pxfm::f_cos(angle), pxfm::f_sin(angle)];
    let along = (x * cos - z * sin) / f64::from(a);
    let across = (x * sin + z * cos) / f64::from(c);
    along * along + across * across - 1.0
}

/// What an iceberg is made of, or may be carved out of.
fn frozen(state: BlockState) -> bool {
    matches!(
        state.block(),
        Block::PACKED_ICE | Block::SNOW_BLOCK | Block::BLUE_ICE
    )
}

fn air() -> BlockState {
    Block::AIR.default_state()
}

impl Iceberg {
    pub(super) fn from_json(json: &Value, sea_level: i32) -> Result<Self, LoadError> {
        Ok(Self {
            ice: predicate::block_state(&json["state"])?,
            sea_level,
        })
    }

    /// Every block of the two halves, of the smoothing and of the two holes, at their
    /// widest and tallest: under 100,000.
    pub(super) fn cost() -> u64 {
        100_000
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        [x, _, z]: [i32; 3],
    ) -> bool {
        let shape = Shape::draw(random, [x, self.sea_level, z]);
        self.above(region, random, &shape);
        smooth(region, &shape);
        self.below(region, random, &shape);
        let cut = random.next_double() > if shape.oval { 0.1 } else { 0.7 };
        if cut {
            cut_out(region, random, &shape);
        }
        true
    }

    fn above(&self, region: &mut Region<'_>, random: &mut impl RandomSource, shape: &Shape) {
        let reach = shape.reach();
        for x in -reach..reach {
            for z in -reach..reach {
                for y in 0..shape.above {
                    let radius = if shape.oval {
                        let share = 1.0 - square(y) / shape.above as f32;
                        radius_of(share, shape.width)
                    } else {
                        round_radius(random, y, shape.above, shape.width)
                    };
                    if shape.oval || x < radius {
                        let spot = Spot { x, y, z, radius };
                        self.put(region, random, shape, spot, shape.above, reach);
                    }
                }
            }
        }
    }

    fn below(&self, region: &mut Region<'_>, random: &mut impl RandomSource, shape: &Shape) {
        let reach = shape.reach();
        for x in -reach..reach {
            for z in -reach..reach {
                for y in (1 - shape.below..0).rev() {
                    let long = if shape.oval {
                        let share = 1.0 - square(y) / (shape.below as f32 * 8.0);
                        (reach as f32 * share).ceil() as i32
                    } else {
                        reach
                    };
                    let radius = steep_radius(random, -y, shape.below, shape.width);
                    if x < radius {
                        let spot = Spot { x, y, z, radius };
                        self.put(region, random, shape, spot, shape.below, long);
                    }
                }
            }
        }
    }

    /// Fills the block of `spot` if it is within the shape and takes ice: `height` is
    /// that of its half, `long` the long axis of its layer.
    fn put(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        shape: &Shape,
        Spot { x, y, z, radius }: Spot,
        height: i32,
        long: i32,
    ) {
        // Under 0 inside; the rim is where a block may be missing.
        let (inside, rim) = if shape.oval {
            // The oval narrows towards the top.
            let top = height - y;
            let narrow = if y > 0 && top <= 3 {
                shape.narrow - (4 - top)
            } else {
                shape.narrow
            };
            (inside_oval([x, z], long, narrow, shape.angle), None)
        } else {
            let rough = 10.0 * random.next_float().clamp(0.2, 0.8) / radius as f32;
            let square = f64::from(x * x + z * z) - f64::from(radius * radius);
            (f64::from(rough) + square, Some(()))
        };
        // Not a number on the axis of an oval with no width: outside.
        if inside.is_nan() || inside >= 0.0 {
            return;
        }
        let rim = match rim {
            Some(()) => f64::from(-6 - random.next_int_bounded(3)),
            None => -0.5,
        };
        if inside > rim && random.next_double() > 0.9 {
            return;
        }
        let at = shape.at([x, y, z]);
        let there = region.block(at);
        let block = there.block();
        if !(there.air() || matches!(block, Block::SNOW_BLOCK | Block::ICE | Block::WATER)) {
            return;
        }
        let patchy = !shape.oval || random.next_double() > 0.05;
        let divisor = if shape.oval { 3 } else { 2 };
        let snow = shape.snowy && block != Block::WATER && {
            let drawn = random.next_int_bounded((height / divisor).max(1));
            f64::from(height - y) <= f64::from(drawn) + f64::from(height) * 0.6 && patchy
        };
        let state = if snow {
            Block::SNOW_BLOCK.default_state()
        } else {
            self.ice
        };
        region.set_block(at, state, 3);
    }
}

/// Takes away the parts over the sea which hang over air or stick out alone.
fn smooth(region: &mut Region<'_>, shape: &Shape) {
    let reach = if shape.oval {
        shape.long
    } else {
        shape.width / 2
    };
    for x in -reach..=reach {
        for z in -reach..=reach {
            for y in 0..=shape.above {
                let at = shape.at([x, y, z]);
                let state = region.block(at);
                if !frozen(state) && state.block() != Block::SNOW {
                    continue;
                }
                if region.block(step(at, DOWN)).air() {
                    region.set_block(at, air(), 3);
                    region.set_block(shape.at([x, y + 1, z]), air(), 3);
                } else if frozen(state) {
                    let sides = super::HORIZONTAL.map(|side| region.block(step(at, side)));
                    if sides.iter().filter(|side| !frozen(**side)).count() >= 3 {
                        region.set_block(at, air(), 3);
                    }
                }
            }
        }
    }
}

/// Where a hole starts, at one side of the centre.
fn beside(random: &mut impl RandomSource, width: i32) -> i32 {
    let near = random.next_int_bounded((width / 2 - 2).max(1));
    if random.next_bool() {
        width / 2 + 1 - random.next_int_bounded((width - width / 2 - 1).max(1))
    } else {
        near
    }
}

/// Hollows out one side: air over the sea, water under it.
fn cut_out(region: &mut Region<'_>, random: &mut impl RandomSource, shape: &Shape) {
    let signs = [(); 2].map(|()| if random.next_bool() { -1 } else { 1 });
    let mut off = [(); 2].map(|()| beside(random, shape.width));
    if shape.oval {
        off = [random.next_int_bounded((shape.long - 5).max(1)); 2];
    }
    let middle = [signs[0] * off[0], signs[1] * off[1]];
    let angle = if shape.oval {
        shape.angle + std::f64::consts::FRAC_PI_2
    } else {
        random.next_double() * 2.0 * std::f64::consts::PI
    };
    let carve = |region: &mut Region<'_>, radius: i32, y: i32| {
        let a = radius + 1 + shape.long / 3;
        let c = (radius - 3).min(3) + shape.narrow / 2 - 1;
        for x in -a..a {
            for z in -a..a {
                let inside = inside_oval([x - middle[0], z - middle[1]], a, c, angle);
                if inside.is_nan() || inside >= 0.0 {
                    continue;
                }
                let at = shape.at([x, y, z]);
                if !frozen(region.block(at)) {
                    continue;
                }
                if y < 0 {
                    region.set_block(at, Block::WATER.default_state(), 3);
                } else {
                    region.set_block(at, air(), 3);
                    let up = step(at, UP);
                    if region.block(up).block() == Block::SNOW {
                        region.set_block(up, air(), 3);
                    }
                }
            }
        }
    };
    for y in 0..shape.above - 3 {
        let radius = round_radius(random, y, shape.above, shape.width);
        carve(region, radius, y);
    }
    // The bottom is drawn anew before each layer.
    let mut y = -1;
    while y > random.next_int_bounded(5) - shape.above {
        let radius = steep_radius(random, -y, shape.above, shape.width);
        carve(region, radius, y);
        y -= 1;
    }
}

/// Blue ice grows from packed ice, under the sea.
pub(super) fn blue_ice(
    region: &mut Region<'_>,
    random: &mut impl RandomSource,
    origin: [i32; 3],
    sea_level: i32,
) -> bool {
    let is = |region: &Region<'_>, at, block| region.block(at).block() == block;
    if origin[1] > sea_level - 1 {
        return false;
    }
    let wet = is(region, origin, Block::WATER) || is(region, step(origin, DOWN), Block::WATER);
    let sides = 0..survival::STEPS.len();
    let held = sides
        .clone()
        .any(|side| side != DOWN && is(region, step(origin, side), Block::PACKED_ICE));
    if !wet || !held {
        return false;
    }
    let ice = Block::BLUE_ICE.default_state();
    region.set_block(origin, ice, 2);
    for _ in 0..200 {
        let y = random.next_int_bounded(5) - random.next_int_bounded(6);
        let spread = if y < 2 { 3 + y / 2 } else { 3 };
        if spread < 1 {
            continue;
        }
        let [x, z] =
            [(); 2].map(|()| random.next_int_bounded(spread) - random.next_int_bounded(spread));
        let at = super::offset_by(origin, [x, y, z]);
        let there = region.block(at);
        let takes =
            there.air() || matches!(there.block(), Block::WATER | Block::PACKED_ICE | Block::ICE);
        if takes
            && sides
                .clone()
                .any(|side| is(region, step(at, side), Block::BLUE_ICE))
        {
            region.set_block(at, ice, 2);
        }
    }
    true
}

/// 200 blocks looked at, and their neighbours.
pub(super) fn blue_ice_cost() -> u64 {
    1_600
}
