//! The bounds of a density function (`util/Interval`). They are not merely indicative:
//! `min`, `max` and `clamp` use them to discard a branch, so they must be those of
//! vanilla, as `f32` and bit-exact. Two `NaN`: unknown bound (`NaI`).

#[derive(Clone, Copy, Debug)]
pub(super) struct Interval {
    pub min: f32,
    pub max: f32,
}

/// Java's `Math.min`: `NaN` wins and `-0.0 < 0.0`, which `f32::min` does not do.
pub(super) fn java_min(a: f32, b: f32) -> f32 {
    if a.is_nan() || a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

pub(super) fn java_max(a: f32, b: f32) -> f32 {
    if a.is_nan() || a > b || (a == b && b.is_sign_negative()) {
        a
    } else {
        b
    }
}

impl Interval {
    pub const NAI: Self = Self::new(f32::NAN, f32::NAN);
    pub const INFINITE: Self = Self::new(f32::NEG_INFINITY, f32::INFINITY);

    pub const fn new(min: f32, max: f32) -> Self {
        Self { min, max }
    }

    pub const fn exact(value: f32) -> Self {
        Self::new(value, value)
    }

    pub fn symmetric(bound: f32) -> Self {
        Self::new(-bound, bound)
    }

    pub fn is_nai(self) -> bool {
        self.min.is_nan() || self.max.is_nan()
    }

    /// `NaI` as soon as a bound is meaningless.
    fn checked(min: f32, max: f32) -> Self {
        if min.is_nan() || max.is_nan() {
            Self::NAI
        } else {
            Self::new(min, max)
        }
    }

    fn contains(self, value: f32) -> bool {
        value >= self.min && value <= self.max
    }

    /// The smallest interval containing both; `NaI` does not count.
    pub fn union(self, other: Self) -> Self {
        match (self.is_nai(), other.is_nai()) {
            (true, _) => other,
            (_, true) => self,
            _ => Self::new(java_min(self.min, other.min), java_max(self.max, other.max)),
        }
    }

    pub fn add(self, other: Self) -> Self {
        Self::checked(self.min + other.min, self.max + other.max)
    }

    pub fn sub(self, other: Self) -> Self {
        Self::checked(self.min - other.max, self.max - other.min)
    }

    pub fn mul(self, other: Self) -> Self {
        if self.is_nai() || other.is_nai() {
            return Self::NAI;
        }
        // Zero times infinity is zero, for a bound.
        let product = |a: f32, b: f32| if a != 0.0 && b != 0.0 { a * b } else { 0.0 };
        let low = [product(self.min, other.min), product(self.min, other.max)];
        let high = [product(self.max, other.min), product(self.max, other.max)];
        Self::new(
            java_min(java_min(low[0], low[1]), java_min(high[0], high[1])),
            java_max(java_max(low[0], low[1]), java_max(high[0], high[1])),
        )
    }

    pub fn reciprocal(self) -> Self {
        if self.is_nai() || (self.min == 0.0 && self.max == 0.0) {
            Self::NAI
        } else if !self.contains(0.0) {
            Self::new(1.0 / self.max, 1.0 / self.min)
        } else if self.max == 0.0 {
            Self::new(f32::NEG_INFINITY, 1.0 / self.min)
        } else if self.min == 0.0 {
            Self::new(1.0 / self.max, f32::INFINITY)
        } else {
            Self::INFINITE
        }
    }

    pub fn min(self, other: Self) -> Self {
        if self.is_nai() || other.is_nai() {
            return Self::NAI;
        }
        Self::new(java_min(self.min, other.min), java_min(self.max, other.max))
    }

    pub fn max(self, other: Self) -> Self {
        if self.is_nai() || other.is_nai() {
            return Self::NAI;
        }
        Self::new(java_max(self.min, other.min), java_max(self.max, other.max))
    }

    /// `min <= max` is guaranteed by the caller.
    pub fn clamp(self, min: f32, max: f32) -> Self {
        if self.is_nai() {
            Self::NAI
        } else if self.min >= max {
            Self::exact(max)
        } else if self.max <= min {
            Self::exact(min)
        } else {
            Self::new(java_max(self.min, min), java_min(self.max, max))
        }
    }

    pub fn abs(self) -> Self {
        let (low, high) = (self.min.abs(), self.max.abs());
        let min = if self.contains(0.0) {
            0.0
        } else {
            java_min(low, high)
        };
        Self::checked(min, java_max(low, high))
    }

    pub fn square(self) -> Self {
        let (low, high) = (self.min * self.min, self.max * self.max);
        let min = if self.contains(0.0) {
            0.0
        } else {
            java_min(low, high)
        };
        Self::checked(min, java_max(low, high))
    }

    /// The image under a monotonic function (`Interval.mapMonotonic`).
    pub fn map(self, f: impl Fn(f32) -> f32) -> Self {
        // Rounding turns `NaN` into 0: unknown bounds must stay unknown.
        if self.is_nai() {
            return Self::NAI;
        }
        let (a, b) = (f(self.min), f(self.max));
        Self::checked(java_min(a, b), java_max(a, b))
    }

    pub fn sign(self) -> Self {
        if self.is_nai() {
            Self::NAI
        } else if self.min == self.max {
            Self::exact(super::signum(self.min))
        } else if !self.contains(0.0) {
            Self::exact(if self.min > 0.0 { 1.0 } else { -1.0 })
        } else if self.min == 0.0 {
            Self::new(0.0, 1.0)
        } else if self.max == 0.0 {
            Self::new(-1.0, 0.0)
        } else {
            Self::new(-1.0, 1.0)
        }
    }

    /// The bounds of `first + alpha × (second − first)`.
    pub fn lerp(alpha: Self, first: Self, second: Self) -> Self {
        if alpha.is_nai() || first.is_nai() || second.is_nai() {
            return Self::NAI;
        }
        let mut range = Self::NAI;
        for (a, b) in [
            (first.min, second.min),
            (first.max, second.min),
            (first.min, second.max),
            (first.max, second.max),
        ] {
            range = range.union(Self::lerp_ends(alpha, a, b));
        }
        range
    }

    /// The bounds of `first` moved towards `second` by `alpha`, which may reach past
    /// either. The ends may be infinite, and nothing times an infinity is nothing.
    fn lerp_ends(alpha: Self, first: f32, second: f32) -> Self {
        let times = |a: f32, b: f32| if a != 0.0 && b != 0.0 { a * b } else { 0.0 };
        let finite = first.is_finite() && second.is_finite();
        if !finite && first == second {
            return Self::exact(first);
        }
        let at = |t: f32| {
            if finite {
                return first + times(t, second - first);
            }
            // Their difference would mean nothing: each end is weighted on its own.
            let (kept, taken) = (times(1.0 - t, first), times(t, second));
            let sum = kept + taken;
            // Two opposite infinities: if one end is finite, its part only overflowed, and
            // the other stands. Between two infinite ends there is no value.
            if !sum.is_nan() {
                sum
            } else if first.is_finite() {
                taken
            } else if second.is_finite() {
                kept
            } else {
                f32::NAN
            }
        };
        let (low, high) = (at(alpha.min), at(alpha.max));
        // An infinite end without a value leaves none for the whole mix.
        if !finite && (low.is_nan() || high.is_nan()) {
            Self::NAI
        } else {
            Self::encapsulate(low, high)
        }
    }

    /// Between two values, in order or not; a `NaN` is ignored.
    pub fn encapsulate(a: f32, b: f32) -> Self {
        let exact = |v: f32| {
            if v.is_nan() {
                Self::NAI
            } else {
                Self::exact(v)
            }
        };
        exact(a).union(exact(b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every mix of the values at which a bound is special.
    #[test]
    fn mixes_of_special_ends_keep_their_bounds() {
        const VALUES: [f32; 12] = [
            f32::NEG_INFINITY,
            f32::MIN,
            -2.0,
            -1.0,
            -0.0,
            0.0,
            1e-45,
            0.5,
            1.0,
            2.0,
            f32::MAX,
            f32::INFINITY,
        ];
        let mut digest = 0xcbf2_9ce4_8422_2325_u64;
        let mut mix = |value: f32| {
            let bits = if value.is_nan() {
                0x7fc0_0000
            } else {
                value.to_bits()
            };
            digest = (digest ^ u64::from(bits)).wrapping_mul(0x0100_0000_01b3);
        };
        for (i, &low) in VALUES.iter().enumerate() {
            for &high in &VALUES[i..] {
                for (first, second) in VALUES.iter().flat_map(|&a| VALUES.map(|b| (a, b))) {
                    let range = Interval::lerp_ends(Interval::new(low, high), first, second);
                    mix(range.min);
                    mix(range.max);
                }
            }
        }
        assert_eq!(digest, 0xf483_44db_5874_a856, "{digest:#x}");
    }
}
