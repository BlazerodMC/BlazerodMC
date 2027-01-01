//! Nested cubic splines (`util/CubicSpline`): at each point, a location, a derivative
//! and a value that may itself be a spline of another coordinate.

use super::interval::{Interval, java_max, java_min};

#[derive(Clone, Debug)]
pub(super) enum Spline {
    Constant(f32),
    Points {
        /// The node that gives the coordinate.
        coordinate: usize,
        /// Never empty.
        points: Vec<Point>,
    },
}

#[derive(Clone, Debug)]
pub(super) struct Point {
    pub location: f32,
    pub value: Spline,
    pub derivative: f32,
}

impl Point {
    /// The line of this point, beyond the end of the spline.
    fn extend(&self, input: f32, value: f32) -> f32 {
        if self.derivative == 0.0 {
            value
        } else {
            value + self.derivative * (input - self.location)
        }
    }
}

/// The curve between two neighbouring points: a cubic which leaves each with its derivative.
struct Segment<'a> {
    start: &'a Point,
    end: &'a Point,
}

impl Segment<'_> {
    fn width(&self) -> f32 {
        self.end.location - self.start.location
    }

    /// The value at `input`, from the values `from` and `to` at the two points.
    fn value(&self, input: f32, from: f32, to: f32) -> f32 {
        let (width, rise) = (self.width(), to - from);
        let t = (input - self.start.location) / width;
        // How far each derivative bends the curve away from the straight line.
        let early = self.start.derivative * width - rise;
        let late = rise - self.end.derivative * width;
        let mix = |a: f32, b: f32| a + t * (b - a);
        mix(from, to) + t * (1.0 - t) * mix(early, late)
    }

    /// Bounds of the curve where it can leave those of its end values `from` and `to`:
    /// the bends at their extremes, weighted by the most `t (1 - t)` can be. `None`
    /// for a segment flat at both ends, which stays between them.
    fn overshoot(&self, from: Interval, to: Interval) -> Option<(f32, f32)> {
        if self.start.derivative == 0.0 && self.end.derivative == 0.0 {
            return None;
        }
        let width = self.width();
        let (leaving, arriving) = (self.start.derivative * width, self.end.derivative * width);
        let early = (leaving - to.max + from.min, leaving - to.min + from.max);
        let late = (to.min - arriving - from.max, to.max - arriving - from.min);
        let low = java_min(from.min, to.min) + 0.25 * java_min(early.0, late.0);
        let high = java_max(from.max, to.max) + 0.25 * java_max(early.1, late.1);
        Some((low, high))
    }
}

impl Spline {
    pub fn sample(&self, coordinate_at: &impl Fn(usize) -> f32) -> f32 {
        let (coordinate, points) = match self {
            Self::Constant(value) => return *value,
            Self::Points { coordinate, points } => (*coordinate, points),
        };
        let input = coordinate_at(coordinate);
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return f32::NAN;
        };
        if input.is_nan() {
            return f32::NAN;
        }
        // Outside the points, the line of the nearest one.
        let outside = if input <= first.location {
            Some(first)
        } else {
            (input >= last.location).then_some(last)
        };
        if let Some(point) = outside {
            return point.extend(input, point.value.sample(coordinate_at));
        }
        // The segment starts at the last inner point which the input has reached.
        let inner = &points[1..points.len() - 1];
        let reached = inner.iter().take_while(|p| input >= p.location).count();
        let (start, end) = (&points[reached], &points[reached + 1]);
        let from = start.value.sample(coordinate_at);
        let to = end.value.sample(coordinate_at);
        Segment { start, end }.value(input, from, to)
    }

    /// The bounds vanilla computes, from those of the coordinates.
    pub fn range(&self, coordinate_range: &impl Fn(usize) -> Interval) -> Interval {
        let (coordinate, points) = match self {
            Self::Constant(value) => return Interval::exact(*value),
            Self::Points { coordinate, points } => (*coordinate, points),
        };
        let input = coordinate_range(coordinate);
        if input.is_nai() {
            return input;
        }
        let values: Vec<Interval> = points
            .iter()
            .map(|point| point.value.range(coordinate_range))
            .collect();
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;
        let mut cover = |low: f32, high: f32| {
            min = java_min(min, low);
            max = java_max(max, high);
        };
        // The lines past both ends, where the coordinate reaches them.
        let below = points.first().zip(values.first());
        let below = below.filter(|(point, _)| input.min < point.location);
        let above = points.last().zip(values.last());
        let above = above.filter(|(point, _)| input.max > point.location);
        for ((point, value), edge) in [(below, input.min), (above, input.max)]
            .into_iter()
            .filter_map(|(end, edge)| end.map(|end| (end, edge)))
        {
            for end in [value.min, value.max] {
                let reached = point.extend(edge, end);
                cover(reached, reached);
            }
        }
        for value in &values {
            cover(value.min, value.max);
        }
        for (pair, ends) in points.windows(2).zip(values.windows(2)) {
            let segment = Segment {
                start: &pair[0],
                end: &pair[1],
            };
            if let Some((low, high)) = segment.overshoot(ends[0], ends[1]) {
                cover(low, high);
            }
        }
        if min.is_nan() || max.is_nan() {
            Interval::NAI
        } else {
            Interval::new(min, max)
        }
    }

    /// The number of splines one inside another; 0 for a constant.
    pub fn height(&self) -> u16 {
        match self {
            Self::Constant(_) => 0,
            Self::Points { points, .. } => {
                let inside = points.iter().map(|p| p.value.height()).max();
                inside.unwrap_or(0).saturating_add(1)
            }
        }
    }

    pub fn coordinates(&self, visit: &mut impl FnMut(usize)) {
        if let Self::Points { coordinate, points } = self {
            visit(*coordinate);
            for point in points {
                point.value.coordinates(visit);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SplitMix64.
    struct Draws(u64);

    impl Draws {
        fn next(&mut self, bound: u64) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            (z ^ (z >> 31)) % bound
        }

        /// Quarters, so that locations are met exactly, and the odd value of its own.
        fn number(&mut self) -> f32 {
            match self.next(16) {
                0 => -0.0,
                1 => 0.0,
                2 => self.next(1 << 20) as f32 * 0.000_37 - 190.0,
                _ => (self.next(41) as f32 - 20.0) * 0.25,
            }
        }

        fn spline(&mut self, depth: u32) -> Spline {
            if depth == 0 || self.next(3) == 0 {
                return Spline::Constant(self.number());
            }
            let mut location = self.number();
            let points = (0..1 + self.next(5))
                .map(|_| {
                    location += 0.25 * (1 + self.next(8)) as f32;
                    let derivative = if self.next(3) == 0 {
                        0.0
                    } else {
                        self.number()
                    };
                    let value = self.spline(depth - 1);
                    Point {
                        location,
                        value,
                        derivative,
                    }
                })
                .collect();
            let coordinate = self.next(3) as usize;
            Spline::Points { coordinate, points }
        }

        fn coordinate(&mut self) -> f32 {
            match self.next(24) {
                0 => f32::NAN,
                1 => f32::INFINITY,
                2 => f32::NEG_INFINITY,
                _ => self.number() * 2.0,
            }
        }
    }

    /// FNV-1a over the bits, one NaN for all.
    fn mix(digest: &mut u64, value: f32) {
        let bits = if value.is_nan() {
            0x7fc0_0000
        } else {
            value.to_bits()
        };
        *digest = (*digest ^ u64::from(bits)).wrapping_mul(0x0100_0000_01b3);
    }

    /// Values and bounds of random splines, to the bit: what the vectors against vanilla
    /// reach only in part (no derivative, nested ends, unknown or infinite inputs).
    #[test]
    fn random_splines_keep_their_values_and_bounds() {
        let mut draws = Draws(346);
        let mut digest = 0xcbf2_9ce4_8422_2325;
        for _ in 0..20_000 {
            let spline = draws.spline(3);
            for _ in 0..8 {
                let at = [(); 3].map(|()| draws.coordinate());
                mix(&mut digest, spline.sample(&|i| at[i]));
                let ends = [(); 3].map(|()| {
                    let (a, b) = (draws.coordinate(), draws.coordinate());
                    if a.is_nan() || b.is_nan() {
                        Interval::new(a, b)
                    } else {
                        Interval::new(a.min(b), a.max(b))
                    }
                });
                let range = spline.range(&|i| ends[i]);
                mix(&mut digest, range.min);
                mix(&mut digest, range.max);
            }
        }
        assert_eq!(digest, 0x72cc_eba0_7830_a116, "{digest:#x}");
    }
}
