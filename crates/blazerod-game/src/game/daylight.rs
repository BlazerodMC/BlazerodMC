//! The daylight detector (`DaylightDetectorBlock`): every second its power follows the light
//! of the sky and the height of the sun, or the dark when it is inverted.

use blazerod_data::{Block, BlockState, properties};
use blazerod_world::ChunkPos;
use blazerod_worldgen::mth;

use super::Game;
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::collision::BlockView;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

/// The game ticks between two looks at the sky.
const PERIOD: i64 = 20;
const DAY: i64 = 24_000;
/// The tick of the day at which the sun is straight up.
const NOON: i64 = 6_000;
/// The two control points of the curve which the sun follows from one noon to the next.
const EASE: [f32; 2] = [0.362, 0.241];
const CLOSE: f32 = 1.0E-5;

/// One coordinate of a Bezier curve from 0 to 1 with the controls `first` and `second`, as the
/// factors of `t`, its square and its cube.
#[derive(Clone, Copy)]
struct Curve([f32; 3]);

impl Curve {
    fn new(first: f32, second: f32) -> Self {
        Self([
            3.0 * first,
            -6.0 * first + 3.0 * second,
            3.0 * first - 3.0 * second + 1.0,
        ])
    }

    fn at(self, t: f32) -> f32 {
        let [one, two, three] = self.0;
        ((three * t + two) * t + one) * t
    }

    fn slope(self, t: f32) -> f32 {
        let [one, two, three] = self.0;
        (3.0 * three * t + 2.0 * two) * t + one
    }

    /// The `t` at which the curve reaches `x`: four steps along the slope, then halves.
    fn solve(self, x: f32) -> f32 {
        let mut t = x;
        for _ in 0..4 {
            let error = self.at(t) - x;
            if error.abs() < CLOSE {
                return t;
            }
            let slope = self.slope(t);
            if slope < CLOSE {
                break;
            }
            t -= (error / slope).clamp(-0.25, 0.25);
        }
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        // More halves than a float can tell apart.
        for _ in 0..64 {
            let error = self.at(t) - x;
            if error.abs() < CLOSE || low >= high {
                break;
            }
            if error < 0.0 {
                low = t;
            } else {
                high = t;
            }
            t = f32::midpoint(high, low);
        }
        t
    }
}

/// The `sun_angle` of the overworld at `time`, in degrees: 0 at noon.
fn sun_angle(time: i64) -> f32 {
    let since = (time.rem_euclid(DAY) - NOON).rem_euclid(DAY);
    let [x, y] = EASE;
    let t = Curve::new(x, 1.0 - x).solve(since as f32 / DAY as f32);
    Curve::new(y, 1.0 - y).at(t) * 360.0
}

/// The power of a detector under `sky` light at `time`.
fn power(sky: u8, inverted: bool, time: i64) -> u8 {
    if inverted {
        return 15 - sky.min(15);
    }
    if sky == 0 {
        return 0;
    }
    let angle = sun_angle(time) * (std::f64::consts::PI / 180.0) as f32;
    // It looks a fifth of the way towards where the sun is up.
    let up = if angle < std::f32::consts::PI {
        0.0
    } else {
        std::f32::consts::TAU
    };
    let angle = angle + (up - angle) * 0.2;
    let lit = f32::from(sky) * mth::cos(angle);
    (lit + 0.5).floor().clamp(0.0, 15.0) as u8
}

impl Game {
    pub(super) fn tick_detectors(&mut self) {
        if self.chunks.time % PERIOD != 0 {
            return;
        }
        for pos in self.chunks.detectors().to_vec() {
            let levels = self.tickets.levels(ChunkPos {
                x: pos[0] >> 4,
                z: pos[2] >> 4,
            });
            if levels.loading <= BLOCK_TICKING_LEVEL && levels.simulation <= BLOCK_TICKING_LEVEL {
                self.read_sky(pos);
            }
        }
    }

    fn read_sky(&mut self, pos @ [x, y, z]: [i32; 3]) {
        let state = self.chunks.block_state(x, y, z);
        let Some(state) = state.filter(|state| state.block() == Block::DAYLIGHT_DETECTOR) else {
            return;
        };
        let sky = self.chunks.sky_light(x, y, z);
        let sky = sky.saturating_sub(self.sky_darken());
        let inverted = state.get(properties::INVERTED) == Some(true);
        let new = power(sky, inverted, self.day_time());
        if let Some(new) = state.set(properties::POWER, new)
            && new != state
        {
            self.chunks.change_block(pos, new, UPDATE_ALL);
        }
    }

    /// A player's hand turns the detector at `pos` over.
    pub(super) fn invert_detector(&mut self, pos: [i32; 3], state: BlockState) {
        let inverted = state.get(properties::INVERTED) == Some(true);
        if let Some(turned) = state.set(properties::INVERTED, !inverted) {
            self.chunks.change_block(pos, turned, UPDATE_CLIENTS);
            self.read_sky(pos);
        }
    }
}

#[cfg(test)]
mod tests;
