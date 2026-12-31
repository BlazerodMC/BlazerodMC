//! What bites (`FishingHook.catchingFish`, `calculateOpenWater`): a wait for a fish, its way
//! to the bobber, and the moment it can be reeled in.

use blazerod_data::{Block, Fluid};
use blazerod_worldgen::mth::{cos, sin};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::Bobber;
use crate::body::state_at;
use crate::collision::BlockView;

/// What the water shows of the fish, for the game to send.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Ripple {
    /// Far fish: drops which splash at `at`.
    Tease { at: [f64; 3], count: i32 },
    /// The wake of one on its way, which heads `[sin, cos]`.
    Wake {
        at: [f64; 3],
        heading: [f32; 2],
        bubble: bool,
    },
    /// It bites: the splash and its sound, of this pitch.
    Bite { pitch: f32 },
}

/// `Mth.nextInt`, both ends reached.
fn between(random: &mut LegacyRandom, low: i32, high: i32) -> i32 {
    random.next_int_bounded(high - low + 1) + low
}

/// `Mth.nextFloat`.
fn within(random: &mut LegacyRandom, low: f32, high: f32) -> f32 {
    random.next_float() * (high - low) + low
}

impl Bobber {
    fn set_biting(&mut self, biting: bool, random: &mut LegacyRandom) {
        self.dirty |= self.biting != biting;
        self.biting = biting;
        // It is pulled down as the fish takes it.
        if biting {
            self.velocity[1] = f64::from(-0.4 * within(random, 0.6, 1.0));
            self.needs_sync = true;
        }
    }

    /// One tick of a bobber in water. `rain` and `open_sky` are of the cell above it.
    pub(crate) fn fish(
        &mut self,
        world: &impl BlockView,
        random: &mut LegacyRandom,
        rain: bool,
        open_sky: bool,
    ) -> Vec<Ripple> {
        let mut shown = Vec::new();
        let mut speed = 1;
        if random.next_float() < 0.25 && rain {
            speed += 1;
        }
        if random.next_float() < 0.5 && !open_sky {
            speed -= 1;
        }
        let [x, y, z] = self.position;
        // Just above the block the bobber is in.
        let surface = y.floor() + 1.0;
        let water = |at: [f64; 3]| {
            let cell = [at[0], at[1] - 1.0, at[2]].map(|c| c.floor() as i32);
            state_at(world, cell).block() == Block::WATER
        };
        if self.nibble > 0 {
            self.nibble -= 1;
            if self.nibble <= 0 {
                (self.until_lured, self.until_hooked) = (0, 0);
                self.set_biting(false, random);
            }
        } else if self.until_hooked > 0 {
            self.until_hooked -= speed;
            if self.until_hooked > 0 {
                self.fish_angle += random.triangle(0.0, 9.188) as f32;
                let angle = self.fish_angle * (std::f32::consts::PI / 180.0);
                let heading = [sin(angle), cos(angle)];
                let far = |part: f32| f64::from(part * self.until_hooked as f32 * 0.1);
                let at = [x + far(heading[0]), surface, z + far(heading[1])];
                if water(at) {
                    let bubble = random.next_float() < 0.15;
                    shown.push(Ripple::Wake {
                        at,
                        heading,
                        bubble,
                    });
                }
            } else {
                let pitch = 1.0 + (random.next_float() - random.next_float()) * 0.4;
                shown.push(Ripple::Bite { pitch });
                self.nibble = between(random, 20, 40);
                self.set_biting(true, random);
            }
        } else if self.until_lured > 0 {
            self.until_lured -= speed;
            let left = self.until_lured;
            let chance = 0.15
                + match left {
                    ..20 => (20 - left) as f32 * 0.05,
                    20..40 => (40 - left) as f32 * 0.02,
                    40..60 => (60 - left) as f32 * 0.01,
                    _ => 0.0,
                };
            if random.next_float() < chance {
                let angle = within(random, 0.0, 360.0) * (std::f32::consts::PI / 180.0);
                let far = within(random, 25.0, 60.0);
                let off = |part: f32| f64::from(part * far) * 0.1;
                let at = [x + off(sin(angle)), surface, z + off(cos(angle))];
                if water(at) {
                    let count = 2 + random.next_int_bounded(2);
                    shown.push(Ripple::Tease { at, count });
                }
            }
            if self.until_lured <= 0 {
                self.fish_angle = within(random, 0.0, 360.0);
                self.until_hooked = between(random, 20, 80);
            }
        } else {
            self.until_lured = between(random, 100, 600) - self.lure;
        }
        shown
    }

    /// `calculateOpenWater`: around the bobber, layers of 5 by 5 from one below to two above,
    /// each all water or all air, with no water above air.
    pub(crate) fn open_water_at(world: &impl BlockView, [x, y, z]: [i32; 3]) -> bool {
        #[derive(Clone, Copy, PartialEq)]
        enum Kind {
            Air,
            Water,
            Neither,
        }
        let kind = |cell| {
            let state = state_at(world, cell);
            if state.air() || state.block() == Block::LILY_PAD {
                Kind::Air
            } else if state.fluid() == Fluid::WATER
                && state.fluid_amount() == 8
                && state.collision_shape().is_empty()
            {
                Kind::Water
            } else {
                Kind::Neither
            }
        };
        let mut below = Kind::Neither;
        (-1..=2).all(|dy| {
            let mut cells = (-2..=2).flat_map(|dx| (-2..=2).map(move |dz| (dx, dz)));
            let first = kind([x - 2, y + dy, z - 2]);
            let alike = cells.all(|(dx, dz)| kind([x + dx, y + dy, z + dz]) == first);
            let fits = alike
                && match first {
                    Kind::Air => below != Kind::Neither,
                    Kind::Water => below != Kind::Air,
                    Kind::Neither => false,
                };
            below = first;
            fits
        })
    }
}
