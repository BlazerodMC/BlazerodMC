//! The value providers of datapacks (`IntProvider`, `FloatProvider`,
//! `HeightProvider`): a number drawn from a generator, as carvers and features ask.
//!
//! A provider whose draw vanilla would fail on is refused when it is read, unless it
//! sits in a weighted list with a weight of 0, never to be drawn. Where only a later
//! draw of a very biased provider can fail, which takes absurd numbers, it gives the
//! minimum instead. One with a float
//! which is not finite is refused too, although vanilla draws from some of those.

use serde_json::Value;

use crate::random::RandomSource;

/// What vertical anchors resolve against (`VerticalAnchor.Context`).
#[derive(Clone, Copy, Debug)]
pub struct Anchors {
    pub min_y: i32,
    pub height: i32,
    pub sea_level: i32,
}

/// `DimensionType.MIN_Y` and `MAX_Y`, which bound the offset of an anchor.
const OFFSETS: std::ops::RangeInclusive<i64> = -2032..=2031;

impl Anchors {
    /// The height a `VerticalAnchor` stands for.
    pub fn resolve(&self, json: &Value) -> Option<i32> {
        let (kind, offset) = json.as_object().filter(|a| a.len() == 1)?.iter().next()?;
        let offset = int(offset).filter(|&o| OFFSETS.contains(&i64::from(o)))?;
        Some(match kind.as_str() {
            "absolute" => offset,
            "above_bottom" => self.min_y.saturating_add(offset),
            "below_top" => self.min_y.saturating_add(self.height - 1 - offset),
            "relative_to_sea_level" => self.sea_level.wrapping_add(offset),
            _ => return None,
        })
    }
}

/// `Codec.INT` (`Number.intValue`): the whole part of any number, of which the low 32
/// bits are kept.
fn int(json: &Value) -> Option<i32> {
    if let Some(number) = json.as_i64() {
        return Some(number as i32);
    }
    if let Some(number) = json.as_u64() {
        return Some(number as i32);
    }
    // The remainder is exact, and smaller than an `i64`.
    let low = json.as_f64()?.trunc() % 4_294_967_296.0;
    Some(low as i64 as i32)
}

fn float(json: &Value) -> Option<f32> {
    json.as_f64().map(|f| f as f32).filter(|f| f.is_finite())
}

/// The type of a dispatched codec, without its namespace.
fn kind(json: &Value) -> Option<&str> {
    let kind = json.get("type")?.as_str()?;
    Some(kind.strip_prefix("minecraft:").unwrap_or(kind))
}

/// Whether `min..=max` can be drawn from: its size is an `int`.
fn drawable(min: i32, max: i32) -> bool {
    min <= max && i64::from(max) - i64::from(min) < i64::from(i32::MAX)
}

/// `Mth.randomBetweenInclusive`.
fn between(random: &mut impl RandomSource, min: i32, max: i32) -> i32 {
    random.next_int_between(min, max)
}

/// `Mth.nextInt`, which draws nothing from an empty range, nor here from one whose
/// size is not an `int`.
fn next_in(random: &mut impl RandomSource, min: i32, max: i32) -> i32 {
    if min < max && drawable(min, max) {
        between(random, min, max)
    } else {
        min
    }
}

/// `Mth.normal`, clamped.
pub(crate) fn normal(random: &mut impl RandomSource, [mean, deviation, min, max]: [f32; 4]) -> f32 {
    let value = mean + random.next_gaussian() as f32 * deviation;
    // `Math.clamp`, for which -0.0 is below 0.0.
    let low = if value.total_cmp(&min).is_lt() {
        min
    } else {
        value
    };
    if max.total_cmp(&low).is_lt() {
        max
    } else {
        low
    }
}

/// The two halves of the plateau of a trapezoid of integers, `range` wide: `None` where
/// vanilla would draw from nothing.
fn halves(range: i32, plateau: i32) -> Option<[i32; 2]> {
    let start = range.wrapping_sub(plateau) / 2;
    let end = range.wrapping_sub(start);
    (drawable(0, start) && drawable(0, end)).then_some([start, end])
}

/// Whether a trapezoid of integers can be drawn from. Vanilla computes its width in
/// an `int`, which may wrap.
fn trapezoid_drawable(min: i32, max: i32, plateau: i32) -> bool {
    let width = max.wrapping_sub(min);
    if plateau >= width {
        drawable(min, max)
    } else {
        halves(width, plateau).is_some()
    }
}

/// The draw of a trapezoid for which [`trapezoid_drawable`] holds.
fn trapezoid(random: &mut impl RandomSource, min: i32, max: i32, plateau: i32) -> i32 {
    let width = max.wrapping_sub(min);
    match halves(width, plateau) {
        Some([start, end]) if plateau < width => {
            let first = between(random, 0, end);
            min.wrapping_add(first)
                .wrapping_add(between(random, 0, start))
        }
        _ => between(random, min, max),
    }
}

/// `max - min - inner + 1` of the biased heights, in an `int` which may wrap: nothing
/// is drawn unless it is positive.
fn span(min: i32, max: i32, inner: i32) -> i32 {
    max.wrapping_sub(min).wrapping_sub(inner).wrapping_add(1)
}

/// `WeightedList`, not empty.
#[derive(Clone, Debug)]
pub struct Weighted<T> {
    entries: Vec<(T, i32)>,
    /// The sum of the weights up to each entry: a draw does not walk the list, which a
    /// datapack may make long.
    ends: Vec<i32>,
    total: i32,
}

impl<T> Weighted<T> {
    pub(crate) fn from_json(json: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<Self> {
        let mut total = 0_i32;
        let entries = json.as_array()?.iter().map(|entry| {
            let weight = int(entry.get("weight")?).filter(|&w| w >= 0)?;
            total = total.checked_add(weight)?;
            Some((read(entry.get("data")?)?, weight))
        });
        let entries: Vec<_> = entries.collect::<Option<_>>()?;
        let ends = entries.iter().scan(0, |end, (_, weight)| {
            *end += weight;
            Some(*end)
        });
        let ends = ends.collect();
        (total > 0).then_some(Self {
            entries,
            ends,
            total,
        })
    }

    /// Whether a draw cannot fail: an entry of weight 0 is never drawn.
    fn can_draw(&self, entry: impl Fn(&T) -> bool) -> bool {
        let mut drawn = self.entries.iter().filter(|(_, weight)| *weight > 0);
        drawn.all(|(value, _)| entry(value))
    }

    /// Every entry, in order.
    pub(crate) fn values(&self) -> impl Iterator<Item = &T> {
        self.entries.iter().map(|(value, _)| value)
    }

    pub(crate) fn pick(&self, random: &mut impl RandomSource) -> &T {
        let selection = random.next_int_bounded(self.total);
        // The weights add up to the bound of the draw: one end is past it.
        let chosen = self.ends.partition_point(|&end| end <= selection);
        &self.entries[chosen].0
    }
}

#[derive(Clone, Debug)]
pub enum IntProvider {
    Constant(i32),
    Uniform([i32; 2]),
    BiasedToBottom([i32; 2]),
    VeryBiasedToBottom([i32; 2]),
    Clamped(Box<IntProvider>, [i32; 2]),
    WeightedList(Box<Weighted<IntProvider>>),
    ClampedNormal([f32; 4]),
    Trapezoid { min: i32, max: i32, plateau: i32 },
}

impl IntProvider {
    pub fn from_json(json: &Value) -> Option<Self> {
        Self::parse(json).filter(Self::can_draw)
    }

    /// What vanilla's codec reads, whether or not it can be drawn from.
    fn parse(json: &Value) -> Option<Self> {
        if json.is_number() {
            return int(json).map(Self::Constant);
        }
        let number = |key: &str| int(json.get(key)?);
        let range = |min: &str, max: &str| {
            let range = [number(min)?, number(max)?];
            (range[0] <= range[1]).then_some(range)
        };
        let inclusive = || range("min_inclusive", "max_inclusive");
        Some(match kind(json)? {
            "constant" => Self::Constant(number("value")?),
            "uniform" => Self::Uniform(inclusive()?),
            "biased_to_bottom" => Self::BiasedToBottom(inclusive()?),
            "very_biased_to_bottom" => Self::VeryBiasedToBottom(inclusive()?),
            "clamped" => {
                let source = Self::parse(json.get("source")?)?;
                let bounds = [number("min_inclusive")?, number("max_inclusive")?];
                (bounds[0] <= bounds[1]).then_some(Self::Clamped(Box::new(source), bounds))?
            }
            "weighted_list" => {
                let list = Weighted::from_json(json.get("distribution")?, Self::parse)?;
                Self::WeightedList(Box::new(list))
            }
            "clamped_normal" => {
                let bound = |key| number(key).map(|n| n as f32);
                let parameters = [
                    float(json.get("mean")?)?,
                    float(json.get("deviation")?)?,
                    bound("min_inclusive")?,
                    bound("max_inclusive")?,
                ];
                (parameters[2] <= parameters[3]).then_some(Self::ClampedNormal(parameters))?
            }
            "trapezoid" => {
                let (min, max) = (number("min")?, number("max")?);
                let plateau = number("plateau")?;
                (min <= max && plateau <= max.wrapping_sub(min)).then_some(Self::Trapezoid {
                    min,
                    max,
                    plateau,
                })?
            }
            _ => return None,
        })
    }

    fn can_draw(&self) -> bool {
        match self {
            &(Self::Uniform([min, max])
            | Self::BiasedToBottom([min, max])
            | Self::VeryBiasedToBottom([min, max])) => drawable(min, max),
            Self::Clamped(source, _) => source.can_draw(),
            Self::WeightedList(list) => list.can_draw(Self::can_draw),
            &Self::Trapezoid { min, max, plateau } => {
                if plateau == 0 && max == min.wrapping_neg() {
                    drawable(0, max)
                } else {
                    trapezoid_drawable(min, max, plateau)
                }
            }
            Self::Constant(_) | Self::ClampedNormal(_) => true,
        }
    }

    /// The smallest and largest values drawn (`minInclusive`, `maxInclusive`).
    pub fn bounds(&self) -> [i32; 2] {
        match self {
            &Self::Constant(value) => [value, value],
            &(Self::Uniform(range)
            | Self::BiasedToBottom(range)
            | Self::VeryBiasedToBottom(range)) => range,
            Self::Clamped(source, [min, max]) => {
                let [low, high] = source.bounds();
                [low.max(*min), high.min(*max)]
            }
            Self::WeightedList(list) => {
                let widest = [i32::MAX, i32::MIN];
                list.entries.iter().fold(widest, |[min, max], (entry, _)| {
                    let [low, high] = entry.bounds();
                    [min.min(low), max.max(high)]
                })
            }
            &Self::ClampedNormal([_, _, min, max]) => [min as i32, max as i32],
            &Self::Trapezoid { min, max, .. } => [min, max],
        }
    }

    /// The largest value a draw can give. That of [`Self::bounds`], which is vanilla's,
    /// is lower for a clamped provider whose source lies above its clamp.
    pub fn most(&self) -> i32 {
        match self {
            Self::Clamped(source, [min, max]) => source.most().clamp(*min, *max),
            Self::WeightedList(list) => {
                let drawn = list.entries.iter().filter(|(_, weight)| *weight > 0);
                let most = drawn.map(|(entry, _)| entry.most()).max();
                most.unwrap_or(i32::MIN)
            }
            _ => self.bounds()[1],
        }
    }

    pub fn sample(&self, random: &mut impl RandomSource) -> i32 {
        match self {
            &Self::Constant(value) => value,
            &Self::Uniform([min, max]) => between(random, min, max),
            &Self::BiasedToBottom([min, max]) => {
                let limit = random.next_int_bounded(max - min + 1);
                min + random.next_int_bounded(limit + 1)
            }
            &Self::VeryBiasedToBottom([min, max]) => {
                let first = random.next_int_bounded(max - min + 1);
                let second = random.next_int_bounded(first + 1);
                min + random.next_int_bounded(second + 1)
            }
            Self::Clamped(source, [min, max]) => source.sample(random).clamp(*min, *max),
            Self::WeightedList(list) => list.pick(random).sample(random),
            &Self::ClampedNormal(parameters) => normal(random, parameters) as i32,
            &Self::Trapezoid { min, max, plateau } => {
                if plateau == 0 && max == min.wrapping_neg() {
                    let first = random.next_int_bounded(max + 1);
                    return first - random.next_int_bounded(max + 1);
                }
                trapezoid(random, min, max, plateau)
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum FloatProvider {
    Constant(f32),
    /// The maximum is excluded.
    Uniform([f32; 2]),
    ClampedNormal([f32; 4]),
    Trapezoid {
        min: f32,
        max: f32,
        plateau: f32,
    },
}

impl FloatProvider {
    pub fn from_json(json: &Value) -> Option<Self> {
        if json.is_number() {
            return float(json).map(|value| Self::Constant(value + 0.0));
        }
        let number = |key: &str| float(json.get(key)?);
        Some(match kind(json)? {
            // `ConstantFloat.of` has one zero, the positive one.
            "constant" => Self::Constant(number("value")? + 0.0),
            "uniform" => {
                let range = [number("min_inclusive")?, number("max_exclusive")?];
                (range[0] < range[1]).then_some(Self::Uniform(range))?
            }
            "clamped_normal" => {
                let parameters = [
                    number("mean")?,
                    number("deviation")?,
                    number("min")?,
                    number("max")?,
                ];
                (parameters[2] <= parameters[3]).then_some(Self::ClampedNormal(parameters))?
            }
            "trapezoid" => {
                let (min, max) = (number("min")?, number("max")?);
                let plateau = number("plateau")?;
                (min <= max && plateau <= max - min).then_some(Self::Trapezoid {
                    min,
                    max,
                    plateau,
                })?
            }
            _ => return None,
        })
    }

    /// The `min` and `max` vanilla checks its bounds against.
    pub fn bounds(&self) -> [f32; 2] {
        match *self {
            Self::Constant(value) => [value, value],
            Self::Uniform(range) => range,
            Self::ClampedNormal([_, _, min, max]) | Self::Trapezoid { min, max, .. } => [min, max],
        }
    }

    /// The largest value a draw can give, which a trapezoid with a negative plateau
    /// puts above that of [`Self::bounds`]; infinite when the draw overflows.
    pub fn most(&self) -> f32 {
        match *self {
            Self::Uniform([min, max]) | Self::Trapezoid { min, max, .. }
                if !(max - min).is_finite() =>
            {
                f32::INFINITY
            }
            Self::Trapezoid { min, max, plateau } if plateau < 0.0 => {
                let start = (max - min - plateau) / 2.0;
                let end = max - min - start;
                min + start.max(0.0) + end.max(0.0)
            }
            _ => self.bounds()[1],
        }
    }

    pub fn sample(&self, random: &mut impl RandomSource) -> f32 {
        match *self {
            Self::Constant(value) => value,
            Self::Uniform([min, max]) => random.next_float() * (max - min) + min,
            Self::ClampedNormal(parameters) => normal(random, parameters),
            Self::Trapezoid { min, max, plateau } => {
                let range = max - min;
                let start = (range - plateau) / 2.0;
                let end = range - start;
                let first = random.next_float() * end;
                min + first + random.next_float() * start
            }
        }
    }
}

/// A height, its anchors already resolved.
#[derive(Clone, Debug)]
pub enum HeightProvider {
    Constant(i32),
    Uniform([i32; 2]),
    BiasedToBottom([i32; 2], i32),
    VeryBiasedToBottom([i32; 2], i32),
    Trapezoid([i32; 2], i32),
    WeightedList(Box<Weighted<HeightProvider>>),
}

impl HeightProvider {
    pub fn from_json(json: &Value, anchors: Anchors) -> Option<Self> {
        Self::parse(json, anchors).filter(Self::can_draw)
    }

    /// What vanilla's codec reads, whether or not it can be drawn from.
    fn parse(json: &Value, anchors: Anchors) -> Option<Self> {
        let Some(kind) = kind(json) else {
            return anchors.resolve(json).map(Self::Constant);
        };
        let range = || {
            let min = anchors.resolve(json.get("min_inclusive")?)?;
            let max = anchors.resolve(json.get("max_inclusive")?)?;
            Some([min, max])
        };
        let optional = |key: &str, default| json.get(key).map_or(Some(default), int);
        let inner = || optional("inner", 1).filter(|&inner| inner > 0);
        Some(match kind {
            "constant" => Self::Constant(anchors.resolve(json.get("value")?)?),
            "uniform" => Self::Uniform(range()?),
            "biased_to_bottom" => Self::BiasedToBottom(range()?, inner()?),
            "very_biased_to_bottom" => Self::VeryBiasedToBottom(range()?, inner()?),
            "trapezoid" => Self::Trapezoid(range()?, optional("plateau", 0)?),
            "weighted_list" => {
                let read = |json: &Value| Self::parse(json, anchors);
                let list = Weighted::from_json(json.get("distribution")?, read)?;
                Self::WeightedList(Box::new(list))
            }
            _ => return None,
        })
    }

    /// An empty range gives its minimum and draws nothing.
    fn can_draw(&self) -> bool {
        match self {
            // The first draw of a very biased height has `span` values to draw from.
            Self::Constant(_) | Self::VeryBiasedToBottom(..) => true,
            &Self::Uniform([min, max]) => min > max || drawable(min, max),
            // The second draw is below `limit + inner`, at most `span - 1 + inner`.
            &Self::BiasedToBottom([min, max], inner) => {
                let span = span(min, max, inner);
                span <= 0 || (span - 1).checked_add(inner).is_some()
            }
            &Self::Trapezoid([min, max], plateau) => {
                min > max || trapezoid_drawable(min, max, plateau)
            }
            Self::WeightedList(list) => list.can_draw(Self::can_draw),
        }
    }

    pub fn sample(&self, random: &mut impl RandomSource) -> i32 {
        match self {
            &Self::Constant(value) => value,
            &Self::Uniform([min, max]) if min <= max => between(random, min, max),
            &Self::Uniform([min, _]) => min,
            &Self::BiasedToBottom([min, max], inner) => {
                let span = span(min, max, inner);
                if span <= 0 {
                    return min;
                }
                let limit = random.next_int_bounded(span);
                random.next_int_bounded(limit + inner).wrapping_add(min)
            }
            &Self::VeryBiasedToBottom([min, max], inner) => {
                if span(min, max, inner) <= 0 {
                    return min;
                }
                let upper = next_in(random, min.wrapping_add(inner), max);
                let biased = next_in(random, min, upper.wrapping_sub(1));
                next_in(random, min, biased.wrapping_sub(1).wrapping_add(inner))
            }
            &Self::Trapezoid([min, max], plateau) => {
                if min > max {
                    return min;
                }
                trapezoid(random, min, max, plateau)
            }
            Self::WeightedList(list) => list.pick(random).sample(random),
        }
    }
}
