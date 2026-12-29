//! Placement modifiers (`PlacementModifier`): each turns a position into the positions
//! the next one is given, drawing from the generator of the feature.

use serde_json::Value;

use super::predicate::{Predicate, offset};
use super::{Heightmap, Level, Loader, invalid, kind, offset_by};
use crate::{
    density::LoadError,
    noise::SimplexNoise,
    provider::{HeightProvider, IntProvider},
    random::{LegacyRandom, RandomSource},
};

/// The blocks a placement may reach on `x` and `z`, from the corner of the chunk
/// (`Biome.ALLOWED_FEATURE_DOMAIN_XZ`).
pub(super) const DOMAIN: [i32; 2] = [-16, 31];

#[derive(Debug)]
pub(super) enum Modifier {
    Filter(Filter),
    Count(IntProvider),
    NoiseBasedCount {
        ratio: i32,
        factor: f64,
        offset: f64,
    },
    NoiseThresholdCount {
        level: f64,
        below: i32,
        above: i32,
    },
    CountOnEveryLayer(IntProvider),
    Cuboid {
        xz: IntProvider,
        y: IntProvider,
        edges: bool,
        interior: bool,
    },
    EnvironmentScan {
        up: bool,
        target: Predicate,
        allowed: Predicate,
        steps: i32,
    },
    Heightmap(Heightmap),
    HeightRange(HeightProvider),
    InSquare,
    Offset([IntProvider; 3]),
    RandomlySelected(Vec<Modifier>),
    Fixed(Vec<[i32; 3]>),
}

/// The modifiers which only keep a position or drop it (`PlacementFilter`).
#[derive(Debug)]
pub(super) enum Filter {
    BlockPredicate(Predicate),
    Rarity(i32),
    RandomChance(f32),
    SurfaceRelativeThreshold(Heightmap, [i32; 2]),
    SurfaceWaterDepth(i32),
    Biome,
}

fn wrong<T>(kind: &str, key: &str) -> Result<T, LoadError> {
    invalid(format!("{kind}: invalid {key}"))
}

/// What modifiers read apart from the world.
pub(super) struct Context<'a> {
    pub noise: &'a SimplexNoise,
    /// Whether the biome at a position has the feature being placed. `None` for a
    /// feature placed by another one, which may not filter on biomes.
    pub has_feature: Option<&'a dyn Fn(u16) -> bool>,
}

/// `Biome.BIOME_INFO_NOISE`.
pub(super) fn biome_info_noise() -> SimplexNoise {
    SimplexNoise::without_offset(&mut LegacyRandom::new(2345))
}

impl Filter {
    fn keeps(
        &self,
        level: &impl Level,
        context: &Context,
        random: &mut impl RandomSource,
        pos: [i32; 3],
    ) -> bool {
        let height = |map| level.height(map, pos[0], pos[2]);
        match self {
            Self::BlockPredicate(predicate) => predicate.test(level, pos),
            &Self::Rarity(chance) => random.next_float() < 1.0 / chance as f32,
            &Self::RandomChance(chance) => random.next_float() < chance,
            &Self::SurfaceRelativeThreshold(map, [min, max]) => {
                let surface = i64::from(height(map));
                let y = i64::from(pos[1]);
                surface + i64::from(min) <= y && y <= surface + i64::from(max)
            }
            &Self::SurfaceWaterDepth(depth) => {
                height(Heightmap::WorldSurface) - height(Heightmap::OceanFloor) <= depth
            }
            // Refused at load time in a feature which is not placed by a biome.
            Self::Biome => context
                .has_feature
                .is_some_and(|has_feature| has_feature(level.biome(pos))),
        }
    }
}

impl Modifier {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        let kind = kind(json)?;
        let field = |key: &str| match json.get(key) {
            Some(value) => Ok(value),
            None => invalid(format!("{kind}: no {key}")),
        };
        let int = |key: &str| match field(key)?.as_i64().and_then(|v| i32::try_from(v).ok()) {
            Some(value) => Ok(value),
            None => wrong(kind, key),
        };
        let number = |key: &str| match field(key)?.as_f64() {
            Some(value) => Ok(value),
            None => wrong(kind, key),
        };
        let optional = |key: &str, default| json.get(key).map_or(Ok(default), |_| int(key));
        let flag = |key: &str| json.get(key).map_or(Some(true), Value::as_bool);
        // `IntProviders.codec(min, max)`, which checks the bounds the provider gives.
        let provider = |key: &str, min: i32, max: i32| {
            let provider = IntProvider::from_json(field(key)?);
            let provider = provider.filter(|p| {
                let [low, high] = p.bounds();
                low >= min && high <= max && p.most() <= max
            });
            provider.map_or_else(|| wrong(kind, key), Ok)
        };
        let predicate = |key: &str| Predicate::from_json(field(key)?, loader);
        let map = || Heightmap::from_json(field("heightmap")?);
        let filter = |filter| Ok(Self::Filter(filter));
        Ok(match kind {
            "block_predicate_filter" => {
                return filter(Filter::BlockPredicate(predicate("predicate")?));
            }
            "rarity_filter" => {
                let chance = int("chance")?;
                if chance <= 0 {
                    return wrong(kind, "chance");
                }
                return filter(Filter::Rarity(chance));
            }
            "random_chance" => {
                let chance = number("chance")? as f32;
                if !(0.0..=1.0).contains(&chance) {
                    return wrong(kind, "chance");
                }
                return filter(Filter::RandomChance(chance));
            }
            "surface_relative_threshold_filter" => {
                let min = optional("min_inclusive", i32::MIN)?;
                let max = optional("max_inclusive", i32::MAX)?;
                return filter(Filter::SurfaceRelativeThreshold(map()?, [min, max]));
            }
            "surface_water_depth_filter" => {
                return filter(Filter::SurfaceWaterDepth(int("max_water_depth")?));
            }
            "biome" => return filter(Filter::Biome),
            "count" => Self::Count(provider("count", 0, 4096)?),
            "noise_based_count" => Self::NoiseBasedCount {
                ratio: int("noise_to_count_ratio")?,
                factor: number("noise_factor")?,
                offset: json
                    .get("noise_offset")
                    .map_or(Ok(0.0), |_| number("noise_offset"))?,
            },
            "noise_threshold_count" => Self::NoiseThresholdCount {
                level: number("noise_level")?,
                below: int("below_noise")?,
                above: int("above_noise")?,
            },
            "count_on_every_layer" => Self::CountOnEveryLayer(provider("count", 0, 256)?),
            "cuboid" => {
                let (Some(edges), Some(interior)) =
                    (flag("include_edges"), flag("include_interior"))
                else {
                    return wrong(kind, "include_edges or include_interior");
                };
                Self::Cuboid {
                    xz: provider("xz_size", 1, 16)?,
                    y: provider("y_size", 1, 16)?,
                    edges,
                    interior,
                }
            }
            "environment_scan" => {
                let up = match field("direction_of_search")?.as_str() {
                    Some("up") => true,
                    Some("down") => false,
                    _ => return wrong(kind, "direction_of_search"),
                };
                let steps = int("max_steps")?;
                if !(1..=32).contains(&steps) {
                    return wrong(kind, "max_steps");
                }
                let allowed = match json.get("allowed_search_condition") {
                    Some(json) => Predicate::from_json(json, loader)?,
                    None => Predicate::True,
                };
                Self::EnvironmentScan {
                    up,
                    target: predicate("target_condition")?,
                    allowed,
                    steps,
                }
            }
            "heightmap" => Self::Heightmap(map()?),
            "height_range" => {
                let height = HeightProvider::from_json(field("height")?, loader.anchors);
                Self::HeightRange(height.map_or_else(|| wrong(kind, "height"), Ok)?)
            }
            "in_square" => Self::InSquare,
            "offset" => Self::Offset([
                provider("x", -16, 16)?,
                provider("y", -16, 16)?,
                provider("z", -16, 16)?,
            ]),
            "randomly_selected" => {
                let list = field("placements")?
                    .as_array()
                    .filter(|list| !list.is_empty());
                let Some(list) = list else {
                    return wrong(kind, "placements");
                };
                let read = |json| Self::from_json(json, loader);
                Self::RandomlySelected(list.iter().map(read).collect::<Result<_, _>>()?)
            }
            "fixed_placement" => {
                let list = field("positions")?
                    .as_array()
                    .filter(|list| !list.is_empty());
                let Some(list) = list else {
                    return wrong(kind, "positions");
                };
                let read = |json| offset(json, i32::MAX);
                Self::Fixed(list.iter().map(read).collect::<Result<_, _>>()?)
            }
            other => return invalid(format!("unknown placement modifier {other}")),
        })
    }

    /// Whether it, or one it chooses from, drops positions by their biome.
    pub(super) fn filters_biomes(&self) -> bool {
        match self {
            Self::Filter(Filter::Biome) => true,
            Self::RandomlySelected(list) => list.iter().any(Self::filters_biomes),
            _ => false,
        }
    }

    /// Gives `output` the positions `origin` becomes.
    pub(super) fn modify(
        &self,
        level: &impl Level,
        context: &Context,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        output: &mut Vec<[i32; 3]>,
    ) {
        let [x, y, z] = origin;
        let repeat = |count: i32, output: &mut Vec<_>| {
            output.extend(std::iter::repeat_n(origin, count.max(0) as usize));
        };
        match self {
            Self::Filter(filter) => {
                if filter.keeps(level, context, random, origin) {
                    output.push(origin);
                }
            }
            Self::Count(count) => repeat(count.sample(random), output),
            &Self::NoiseBasedCount {
                ratio,
                factor,
                offset,
            } => {
                let noise = context
                    .noise
                    .sample_2d(f64::from(x) / factor, f64::from(z) / factor);
                let count = ((f64::from(noise) + offset) * f64::from(ratio)).ceil();
                repeat(count as i32, output);
            }
            &Self::NoiseThresholdCount {
                level,
                below,
                above,
            } => {
                let noise = context
                    .noise
                    .sample_2d(f64::from(x) / 200.0, f64::from(z) / 200.0);
                let count = if f64::from(noise) < level {
                    below
                } else {
                    above
                };
                repeat(count, output);
            }
            Self::CountOnEveryLayer(count) => {
                every_layer(level, random, count, origin, output);
            }
            Self::Cuboid {
                xz,
                y: height,
                edges,
                interior,
            } => {
                let height = height.sample(random);
                let [width, length] = [xz.sample(random), xz.sample(random)];
                let at_end = |step: i32, size: i32| i32::from(step == 0 || step == size - 1);
                for dx in 0..width {
                    for dy in 0..height {
                        for dz in 0..length {
                            // On how many of the three axes it is at an end of the box:
                            // one on a face, two or three on an edge, none inside.
                            let ends = at_end(dx, width) + at_end(dy, height) + at_end(dz, length);
                            if (*edges || ends < 2) && (*interior || ends > 0) {
                                output.push(offset_by(origin, [dx, dy, dz]));
                            }
                        }
                    }
                }
            }
            Self::EnvironmentScan {
                up,
                target,
                allowed,
                steps,
            } => {
                if !allowed.test(level, origin) {
                    return;
                }
                let mut pos = origin;
                for _ in 0..*steps {
                    if target.test(level, pos) {
                        output.push(pos);
                        return;
                    }
                    pos[1] = pos[1].wrapping_add(if *up { 1 } else { -1 });
                    if !level.holds(pos[1]) {
                        return;
                    }
                    if !allowed.test(level, pos) {
                        break;
                    }
                }
                if target.test(level, pos) {
                    output.push(pos);
                }
            }
            &Self::Heightmap(map) => {
                let height = level.height(map, x, z);
                if height > level.min_y() {
                    output.push([x, height, z]);
                }
            }
            Self::HeightRange(height) => output.push([x, height.sample(random), z]),
            Self::InSquare => {
                let x = random.next_int_bounded(16).wrapping_add(x);
                let z = random.next_int_bounded(16).wrapping_add(z);
                output.push([x, y, z]);
            }
            Self::Offset(offsets) => {
                let offset = [0, 1, 2].map(|a| offsets[a].sample(random));
                output.push(offset_by(origin, offset));
            }
            Self::RandomlySelected(list) => {
                let chosen = &list[random.next_int_bounded(list.len() as i32) as usize];
                chosen.modify(level, context, random, origin, output);
            }
            Self::Fixed(positions) => {
                let same = |p: &&[i32; 3]| p[0] >> 4 == x >> 4 && p[2] >> 4 == z >> 4;
                output.extend(positions.iter().filter(same));
            }
        }
    }

    /// The blocks on `x` and `z` this modifier can give from those of `domain`
    /// (`modifyXzDomain`).
    pub(super) fn domain(&self, [min, max]: [i32; 2]) -> [i32; 2] {
        match self {
            Self::CountOnEveryLayer(_) | Self::InSquare => [min, max.saturating_add(15)],
            Self::Cuboid { xz, .. } => [min, max.saturating_add(xz.bounds()[1] - 1)],
            Self::Offset([x, _, z]) => [
                min.saturating_add(x.bounds()[0].min(z.bounds()[0])),
                max.saturating_add(x.bounds()[1].max(z.bounds()[1])),
            ],
            Self::RandomlySelected(list) => {
                let domains = list.iter().map(|m| m.domain([min, max]));
                domains
                    .reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
                    .unwrap_or([min, max])
            }
            Self::Fixed(positions) => {
                let section = |block: i32| block >> 4 << 4;
                let widest = [i32::MAX, i32::MIN];
                positions.iter().fold(widest, |[low, high], p| {
                    let [x, z] = [p[0] & 15, p[2] & 15];
                    [
                        low.min(section(min).saturating_add(x.min(z))),
                        high.max(section(max).saturating_add(x.max(z))),
                    ]
                })
            }
            _ => [min, max],
        }
    }

    /// The most positions one position can become and the most work doing so takes, in
    /// a world `height` blocks high.
    pub(super) fn bounds(&self, height: u64) -> (u64, u64) {
        let count = |n: i64| (n.max(0) as u64, n.max(0) as u64 + 1);
        match self {
            Self::Filter(Filter::BlockPredicate(predicate)) => (1, predicate.cost()),
            Self::Count(provider) => count(provider.most().into()),
            &Self::NoiseBasedCount { ratio, offset, .. } => {
                // The noise stays within 2 of zero (`SimplexNoise.RANGE`).
                let most = |noise: f64| ((noise + offset) * f64::from(ratio)).ceil();
                count(most(2.0).max(most(-2.0)).max(0.0) as i64)
            }
            &Self::NoiseThresholdCount { below, above, .. } => count(below.max(above).into()),
            Self::CountOnEveryLayer(provider) => {
                // A layer needs a block of ground and one of air.
                let layers = height / 2 + 1;
                let tries = provider.most().max(0) as u64;
                let positions = tries.saturating_mul(layers);
                (positions, positions.saturating_mul(height))
            }
            Self::Cuboid { xz, y, .. } => {
                let [xz, y] = [xz, y].map(|p| p.most().max(0) as u64);
                (xz * xz * y, xz * xz * y)
            }
            Self::EnvironmentScan {
                target,
                allowed,
                steps,
                ..
            } => {
                let step = target.cost().saturating_add(allowed.cost());
                (1, step.saturating_mul(*steps as u64 + 1))
            }
            Self::RandomlySelected(list) => {
                let bounds = list.iter().map(|m| m.bounds(height));
                bounds.fold((0, 1), |a, b| (a.0.max(b.0), a.1.max(b.1)))
            }
            Self::Fixed(positions) => (positions.len() as u64, positions.len() as u64),
            _ => (1, 1),
        }
    }
}

/// `CountOnEveryLayerPlacement`: as many positions as drawn on each floor of the
/// columns tried, from the top one down, as long as one is found.
fn every_layer(
    level: &impl Level,
    random: &mut impl RandomSource,
    count: &IntProvider,
    origin: [i32; 3],
    output: &mut Vec<[i32; 3]>,
) {
    for layer in 0.. {
        let mut found = false;
        // The count is drawn again at each turn of the loop, as in vanilla.
        let mut i = 0;
        while i < count.sample(random) {
            let x = random.next_int_bounded(16).wrapping_add(origin[0]);
            let z = random.next_int_bounded(16).wrapping_add(origin[2]);
            let start = level.height(Heightmap::MotionBlocking, x, z);
            if let Some(y) = floors(level, [x, start, z]).nth(layer as usize) {
                output.push([x, y, z]);
                found = true;
            }
            i += 1;
        }
        if !found {
            return;
        }
    }
}

/// The floors of the column at `x`, `z`, from `start` down: the empty blocks which rest
/// on a block other than bedrock. Water and lava count as empty.
fn floors(level: &impl Level, [x, start, z]: [i32; 3]) -> impl Iterator<Item = i32> {
    let empty = |state: blazerod_data::BlockState| {
        use blazerod_data::Block;
        state.air() || [Block::WATER, Block::LAVA].contains(&state.block())
    };
    (level.min_y() + 1..=start).rev().filter(move |&y| {
        if !empty(level.block([x, y, z])) {
            return false;
        }
        let below = level.block([x, y - 1, z]);
        !empty(below) && below.block() != blazerod_data::Block::BEDROCK
    })
}
