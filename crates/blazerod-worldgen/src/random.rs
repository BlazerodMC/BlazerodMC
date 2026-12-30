//! The random generators of world generation: same sequences as vanilla for a given
//! seed. Formulas and constants are dictated by compatibility
//! (`world/level/levelgen`). Xoroshiro128++ and SplitMix64 (the seed mixer, David
//! Stafford's variant 13) are by Blackman, Vigna and Stafford: <https://prng.di.unimi.it/>.
//! The 48-bit congruential generator is that of `java.util.Random`.

use md5::{Digest, Md5};

const GOLDEN_RATIO: u64 = 0x9e37_79b9_7f4a_7c15;
const SILVER_RATIO: u64 = 0x6a09_e667_f3bc_c909;
/// 2⁻²⁴ and 2⁻⁵³.
const FLOAT_UNIT: f32 = 1.0 / (1 << 24) as f32;
const DOUBLE_UNIT: f64 = 1.0 / (1u64 << 53) as f64;
const LCG_MULTIPLIER: u64 = 0x5_deec_e66d;
const LCG_MASK: u64 = (1 << 48) - 1;

/// What world generation asks of a generator (`RandomSource`).
pub trait RandomSource {
    fn set_seed(&mut self, seed: i64);
    fn next_int(&mut self) -> i32;
    /// Uniform in `0..bound`. Panics if `bound <= 0`, where vanilla throws.
    fn next_int_bounded(&mut self, bound: i32) -> i32;
    fn next_long(&mut self) -> i64;
    fn next_bool(&mut self) -> bool;
    fn next_float(&mut self) -> f32;
    fn next_double(&mut self) -> f64;
    fn next_gaussian(&mut self) -> f64;
    /// Discards `rounds` draws (`consumeCount`).
    fn consume(&mut self, rounds: u32);
    fn fork(&mut self) -> Random;
    fn fork_positional(&mut self) -> PositionalFactory;

    fn next_int_between(&mut self, min: i32, max_inclusive: i32) -> i32 {
        let bound = max_inclusive.wrapping_sub(min).wrapping_add(1);
        self.next_int_bounded(bound).wrapping_add(min)
    }

    /// Uniform in `origin..bound`.
    fn next_int_in(&mut self, origin: i32, bound: i32) -> i32 {
        assert!(origin < bound, "empty range: {origin}..{bound}");
        origin.wrapping_add(self.next_int_bounded(bound.wrapping_sub(origin)))
    }

    fn triangle(&mut self, mean: f64, spread: f64) -> f64 {
        let first = self.next_double();
        mean + spread * (first - self.next_double())
    }

    fn triangle_f32(&mut self, mean: f32, spread: f32) -> f32 {
        let first = self.next_float();
        mean + spread * (first - self.next_float())
    }
}

/// Marsaglia's polar method: each successful attempt yields two values, the second is
/// kept for the next call.
fn gaussian(random: &mut impl RandomSource) -> (f64, f64) {
    loop {
        let x = 2.0 * random.next_double() - 1.0;
        let y = 2.0 * random.next_double() - 1.0;
        let radius = x * x + y * y;
        if radius < 1.0 && radius != 0.0 {
            // Java's `Math.log` is neither the system's nor quite the correctly rounded
            // logarithm, which is the closest to it: they differ by one bit
            // about once in 80,000.
            let factor = (-2.0 * pxfm::f_log(radius) / radius).sqrt();
            return (x * factor, y * factor);
        }
    }
}

fn mix_stafford_13(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// `XoroshiroRandomSource`: the generator of current worlds.
#[derive(Clone, Debug)]
pub struct XoroshiroRandom {
    low: u64,
    high: u64,
    spare_gaussian: Option<f64>,
}

impl XoroshiroRandom {
    /// Expands a 64-bit seed into a 128-bit state.
    pub fn new(seed: i64) -> Self {
        let low = seed as u64 ^ SILVER_RATIO;
        let high = low.wrapping_add(GOLDEN_RATIO);
        Self::from_state(mix_stafford_13(low), mix_stafford_13(high))
    }

    pub fn from_state(low: u64, high: u64) -> Self {
        // The all-zero state would never leave zero.
        let (low, high) = if low | high == 0 {
            (GOLDEN_RATIO, SILVER_RATIO)
        } else {
            (low, high)
        };
        Self {
            low,
            high,
            spare_gaussian: None,
        }
    }

    /// `RandomSequence.createSequence`: the generator of a named sequence before its first draw.
    #[must_use]
    pub fn sequence(seed: i64, name: Option<&str>) -> Self {
        // `RandomSupport.upgradeSeedTo128bitUnmixed`.
        let mut low = (seed as u64) ^ SILVER_RATIO;
        let mut high = low.wrapping_add(GOLDEN_RATIO);
        if let Some(name) = name {
            let hash = u128::from_be_bytes(Md5::digest(name).into());
            low ^= (hash >> 64) as u64;
            high ^= hash as u64;
        }
        Self::from_state(mix_stafford_13(low), mix_stafford_13(high))
    }

    /// The two words of state, as saved in `random_sequences.dat`.
    #[must_use]
    pub fn state(&self) -> (u64, u64) {
        (self.low, self.high)
    }

    fn step(&mut self) -> u64 {
        let (low, mut high) = (self.low, self.high);
        let result = low.wrapping_add(high).rotate_left(17).wrapping_add(low);
        high ^= low;
        self.low = low.rotate_left(49) ^ high ^ (high << 21);
        self.high = high.rotate_left(28);
        result
    }
}

impl RandomSource for XoroshiroRandom {
    fn set_seed(&mut self, seed: i64) {
        *self = Self::new(seed);
    }

    fn next_int(&mut self) -> i32 {
        self.step() as i32
    }

    /// Lemire's reduction (multiply and reject), on the low 32 bits.
    fn next_int_bounded(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound must be positive: {bound}");
        let bound = bound as u64;
        let mut product = u64::from(self.step() as u32) * bound;
        if u64::from(product as u32) < bound {
            let threshold = (bound as u32).wrapping_neg() % bound as u32;
            while (product as u32) < threshold {
                product = u64::from(self.step() as u32) * bound;
            }
        }
        (product >> 32) as i32
    }

    fn next_long(&mut self) -> i64 {
        self.step() as i64
    }

    fn next_bool(&mut self) -> bool {
        self.step() & 1 != 0
    }

    fn next_float(&mut self) -> f32 {
        (self.step() >> 40) as f32 * FLOAT_UNIT
    }

    fn next_double(&mut self) -> f64 {
        (self.step() >> 11) as f64 * DOUBLE_UNIT
    }

    fn next_gaussian(&mut self) -> f64 {
        self.spare_gaussian.take().unwrap_or_else(|| {
            let (first, second) = gaussian(self);
            self.spare_gaussian = Some(second);
            first
        })
    }

    fn consume(&mut self, rounds: u32) {
        for _ in 0..rounds {
            self.step();
        }
    }

    fn fork(&mut self) -> Random {
        Random::Xoroshiro(Self::from_state(self.step(), self.step()))
    }

    fn fork_positional(&mut self) -> PositionalFactory {
        PositionalFactory::Xoroshiro {
            low: self.step(),
            high: self.step(),
        }
    }
}

/// Generators that draw everything from `next(bits)`, like `java.util.Random`
/// (`BitRandomSource`): same derivations for [`LegacyRandom`] and [`WorldgenRandom`].
trait BitSource {
    /// The next `bits` bits, at most 32.
    fn next_bits(&mut self, bits: u32) -> i32;
    fn reseed(&mut self, seed: i64);
    fn spare_gaussian(&mut self) -> &mut Option<f64>;
    fn split(&mut self) -> Random;
    fn split_positional(&mut self) -> PositionalFactory;
}

impl<T: BitSource> RandomSource for T {
    fn set_seed(&mut self, seed: i64) {
        self.reseed(seed);
    }

    fn next_int(&mut self) -> i32 {
        self.next_bits(32)
    }

    fn next_int_bounded(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound must be positive: {bound}");
        if bound & (bound - 1) == 0 {
            return ((i64::from(bound) * i64::from(self.next_bits(31))) >> 31) as i32;
        }
        loop {
            let sample = self.next_bits(31);
            let result = sample % bound;
            // Overflow signals the last, incomplete bucket: draw again.
            if sample.wrapping_sub(result).wrapping_add(bound - 1) >= 0 {
                return result;
            }
        }
    }

    fn next_long(&mut self) -> i64 {
        let high = i64::from(self.next_bits(32));
        let low = i64::from(self.next_bits(32));
        (high << 32).wrapping_add(low)
    }

    fn next_bool(&mut self) -> bool {
        self.next_bits(1) != 0
    }

    fn next_float(&mut self) -> f32 {
        self.next_bits(24) as f32 * FLOAT_UNIT
    }

    fn next_double(&mut self) -> f64 {
        let high = i64::from(self.next_bits(26));
        let low = i64::from(self.next_bits(27));
        ((high << 27) + low) as f64 * DOUBLE_UNIT
    }

    fn next_gaussian(&mut self) -> f64 {
        if let Some(spare) = self.spare_gaussian().take() {
            return spare;
        }
        let (first, second) = gaussian(self);
        *self.spare_gaussian() = Some(second);
        first
    }

    fn consume(&mut self, rounds: u32) {
        for _ in 0..rounds {
            self.next_bits(32);
        }
    }

    fn fork(&mut self) -> Random {
        self.split()
    }

    fn fork_positional(&mut self) -> PositionalFactory {
        self.split_positional()
    }
}

/// `LegacyRandomSource`: the Nether, the End and derived seeds.
#[derive(Clone, Debug)]
pub struct LegacyRandom {
    state: u64,
    spare_gaussian: Option<f64>,
}

impl LegacyRandom {
    pub fn new(seed: i64) -> Self {
        Self {
            state: (seed as u64 ^ LCG_MULTIPLIER) & LCG_MASK,
            spare_gaussian: None,
        }
    }
}

impl BitSource for LegacyRandom {
    fn next_bits(&mut self, bits: u32) -> i32 {
        self.state = self.state.wrapping_mul(LCG_MULTIPLIER).wrapping_add(11) & LCG_MASK;
        (self.state >> (48 - bits)) as i32
    }

    fn reseed(&mut self, seed: i64) {
        *self = Self::new(seed);
    }

    fn spare_gaussian(&mut self) -> &mut Option<f64> {
        &mut self.spare_gaussian
    }

    fn split(&mut self) -> Random {
        Random::Legacy(Self::new(self.next_long()))
    }

    fn split_positional(&mut self) -> PositionalFactory {
        PositionalFactory::Legacy {
            seed: self.next_long(),
        }
    }
}

/// One of the two algorithms, chosen by the generator settings
/// (`legacy_random_source`).
#[derive(Clone, Debug)]
pub enum Random {
    Xoroshiro(XoroshiroRandom),
    Legacy(LegacyRandom),
}

macro_rules! delegate {
    ($($method:ident($($argument:ident: $type:ty),*) $(-> $output:ty)?;)*) => {$(
        fn $method(&mut self $(, $argument: $type)*) $(-> $output)? {
            match self {
                Self::Xoroshiro(random) => random.$method($($argument),*),
                Self::Legacy(random) => random.$method($($argument),*),
            }
        }
    )*};
}

impl RandomSource for Random {
    delegate! {
        set_seed(seed: i64);
        next_int() -> i32;
        next_int_bounded(bound: i32) -> i32;
        next_long() -> i64;
        next_bool() -> bool;
        next_float() -> f32;
        next_double() -> f64;
        next_gaussian() -> f64;
        consume(rounds: u32);
        fork() -> Random;
        fork_positional() -> PositionalFactory;
    }
}

/// `WorldgenRandom`: the draws of `java.util.Random` on top of either
/// algorithm, with the seeds of structures, carvers and features. As in
/// vanilla, `set_seed` keeps the spare gaussian.
#[derive(Clone, Debug)]
pub struct WorldgenRandom {
    source: Random,
    spare_gaussian: Option<f64>,
}

impl WorldgenRandom {
    pub fn new(source: Random) -> Self {
        Self {
            source,
            spare_gaussian: None,
        }
    }

    /// The decoration seed of a chunk, from its corner (in blocks); returns it.
    pub fn set_decoration_seed(&mut self, seed: i64, block_x: i32, block_z: i32) -> i64 {
        self.set_seed(seed);
        let x_scale = self.next_long() | 1;
        let z_scale = self.next_long() | 1;
        let result = i64::from(block_x)
            .wrapping_mul(x_scale)
            .wrapping_add(i64::from(block_z).wrapping_mul(z_scale))
            ^ seed;
        self.set_seed(result);
        result
    }

    /// The seed of a feature: its index in its step, starting from the decoration seed.
    pub fn set_feature_seed(&mut self, decoration_seed: i64, index: i32, step: i32) {
        let step = i64::from(10_000_i32.wrapping_mul(step));
        self.set_seed(
            decoration_seed
                .wrapping_add(i64::from(index))
                .wrapping_add(step),
        );
    }

    pub fn set_large_feature_seed(&mut self, seed: i64, chunk_x: i32, chunk_z: i32) {
        self.set_seed(seed);
        let x_scale = self.next_long();
        let z_scale = self.next_long();
        let x = i64::from(chunk_x).wrapping_mul(x_scale);
        let z = i64::from(chunk_z).wrapping_mul(z_scale);
        self.set_seed(x ^ z ^ seed);
    }

    pub fn set_large_feature_with_salt(&mut self, seed: i64, x: i32, z: i32, salt: i32) {
        let result = i64::from(x)
            .wrapping_mul(341_873_128_712)
            .wrapping_add(i64::from(z).wrapping_mul(132_897_987_541))
            .wrapping_add(seed)
            .wrapping_add(i64::from(salt));
        self.set_seed(result);
    }
}

impl BitSource for WorldgenRandom {
    fn next_bits(&mut self, bits: u32) -> i32 {
        match &mut self.source {
            Random::Legacy(legacy) => legacy.next_bits(bits),
            Random::Xoroshiro(xoroshiro) => (xoroshiro.step() >> (64 - bits)) as i32,
        }
    }

    fn reseed(&mut self, seed: i64) {
        self.source.set_seed(seed);
    }

    fn spare_gaussian(&mut self) -> &mut Option<f64> {
        &mut self.spare_gaussian
    }

    fn split(&mut self) -> Random {
        self.source.fork()
    }

    fn split_positional(&mut self) -> PositionalFactory {
        self.source.fork_positional()
    }
}

/// The seed of a position (`Mth.getSeed`).
pub(crate) fn position_seed(x: i32, y: i32, z: i32) -> i64 {
    let seed = i64::from(x.wrapping_mul(3_129_871))
        ^ i64::from(z).wrapping_mul(116_129_781)
        ^ i64::from(y);
    seed.wrapping_mul(seed)
        .wrapping_mul(42_317_861)
        .wrapping_add(seed.wrapping_mul(11))
        >> 16
}

/// Java's `String.hashCode`, over UTF-16 units.
fn java_hash(name: &str) -> i32 {
    name.encode_utf16().fold(0, |hash: i32, unit| {
        hash.wrapping_mul(31).wrapping_add(i32::from(unit))
    })
}

/// Independent generators per position or per name (`PositionalRandomFactory`):
/// the order in which they are requested changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionalFactory {
    Xoroshiro { low: u64, high: u64 },
    Legacy { seed: i64 },
}

impl PositionalFactory {
    pub fn at(&self, x: i32, y: i32, z: i32) -> Random {
        let position = position_seed(x, y, z);
        match *self {
            Self::Xoroshiro { low, high } => {
                Random::Xoroshiro(XoroshiroRandom::from_state(position as u64 ^ low, high))
            }
            Self::Legacy { seed } => Random::Legacy(LegacyRandom::new(position ^ seed)),
        }
    }

    /// The generator for a full name, such as `minecraft:terrain`.
    pub fn from_hash_of(&self, name: &str) -> Random {
        match *self {
            Self::Xoroshiro { low, high } => {
                let hash = u128::from_be_bytes(Md5::digest(name).into());
                Random::Xoroshiro(XoroshiroRandom::from_state(
                    (hash >> 64) as u64 ^ low,
                    hash as u64 ^ high,
                ))
            }
            Self::Legacy { seed } => {
                Random::Legacy(LegacyRandom::new(i64::from(java_hash(name)) ^ seed))
            }
        }
    }

    /// With the given seed. The legacy factory ignores its own, as in vanilla.
    pub fn from_seed(&self, seed: i64) -> Random {
        match *self {
            Self::Xoroshiro { low, high } => Random::Xoroshiro(XoroshiroRandom::from_state(
                seed as u64 ^ low,
                seed as u64 ^ high,
            )),
            Self::Legacy { .. } => Random::Legacy(LegacyRandom::new(seed)),
        }
    }
}
