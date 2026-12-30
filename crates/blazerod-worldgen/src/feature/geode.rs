//! `geode` (`GeodeFeature`): shells of blocks around a hollow, shaped by the distance to
//! a few random points, mostly cracked open on one side, with clusters growing inside.

use blazerod_data::{Block, BlockState, Fluid};
use serde_json::Value;

use super::{Level, Loader, invalid, offset_by, predicate, state::StateProvider, survival::STEPS};
use crate::{
    density::LoadError,
    noise::{Noise, NoiseParameters, NoiseStack, PerlinNoise},
    provider::IntProvider,
    random::{LegacyRandom, RandomSource},
    region::Region,
};

/// The furthest from the origin a geode may reach: further than any neighbour of the
/// chunk is wide.
const MOST_OFFSET: i32 = 32;

fn bad<T>(name: &str) -> Result<T, LoadError> {
    invalid(format!("geode: invalid {name}"))
}

/// The places of [`Geode::providers`].
const FILLING: usize = 0;
const INNER: usize = 1;
const ALTERNATE: usize = 2;
const MIDDLE: usize = 3;
const OUTER: usize = 4;

/// Where a block lies, from the centre outwards.
enum Zone {
    Hollow,
    Crack,
    Inner,
    Middle,
    Outer,
}

struct Shape {
    points: Vec<([i32; 3], i32)>,
    /// Empty for a geode which is whole.
    crack_points: Vec<([i32; 3], i32)>,
    /// The least nearness of the hollow and of the inner, middle and outer shells.
    starts: [f64; 4],
    crack: f64,
}

#[derive(Debug)]
pub struct Geode {
    /// Of the hollow, the inner shell, its other block, the middle and the outer shell.
    providers: [StateProvider; 5],
    placements: Vec<BlockState>,
    cannot_replace: Vec<u16>,
    invalid_blocks: Vec<u16>,
    /// The thickness of the hollow and of the three shells, from the inside out.
    layers: [f64; 4],
    crack_chance: f64,
    crack_size: f64,
    crack_offset: i32,
    cluster_chance: f64,
    alternate_chance: f64,
    clusters_on_alternate_only: bool,
    wall: IntProvider,
    points: IntProvider,
    point_offset: IntProvider,
    offsets: [i32; 2],
    noise_multiplier: f64,
    threshold: i64,
    noise: NoiseStack<PerlinNoise>,
}

impl Geode {
    /// `seed` is the one of the world, which alone shapes the noise.
    pub(super) fn from_json(json: &Value, loader: &Loader, seed: i64) -> Result<Self, LoadError> {
        let within = |json: &Value, name: &str, least: f64, most: f64, default: f64| match (
            &json[name],
            json[name].as_f64(),
        ) {
            (Value::Null, _) => Ok(default),
            (_, Some(number)) if (least..=most).contains(&number) => Ok(number),
            _ => bad(name),
        };
        let provider = |name: &str, least: i32, most: i32, default: [i32; 2]| {
            let fits = |p: &IntProvider| p.bounds()[0] >= least && p.bounds()[1] <= most;
            let value = match &json[name] {
                Value::Null => serde_json::json!({"type": "uniform",
                    "min_inclusive": default[0], "max_inclusive": default[1]}),
                value => value.clone(),
            };
            match IntProvider::from_json(&value).filter(fits) {
                Some(provider) => Ok(provider),
                None => bad(name),
            }
        };
        let offset = |name: &str, default: i32| match &json[name] {
            Value::Null => Ok(default),
            value => match value.as_i64().and_then(|n| i32::try_from(n).ok()) {
                Some(n) if (-MOST_OFFSET..=MOST_OFFSET).contains(&n) => Ok(n),
                _ => bad(name),
            },
        };
        let blocks = &json["blocks"];
        let state = |name: &str| StateProvider::from_json(&blocks[name], loader);
        let block = |name: &str| Block::from_name(name).map(Block::id);
        let holders = |name: &str| {
            let mut holders = predicate::holders(&blocks[name], "minecraft:block", block)?;
            holders.sort_unstable();
            Ok::<_, LoadError>(holders)
        };
        let listed = blocks["inner_placements"].as_array();
        let Some(listed) = listed.filter(|list| !list.is_empty()) else {
            return bad("inner_placements");
        };
        let (layers, crack) = (&json["layers"], &json["crack"]);
        let layer = |name, default| within(layers, name, 0.01, 50.0, default);
        let chance = |name, default| within(json, name, 0.0, 1.0, default);
        let offsets = [
            offset("min_gen_offset", -16)?,
            offset("max_gen_offset", 16)?,
        ];
        if offsets[0] > offsets[1] {
            return bad("max_gen_offset");
        }
        let Some(threshold) = json["invalid_blocks_threshold"].as_i64() else {
            return bad("invalid_blocks_threshold");
        };
        Ok(Self {
            providers: [
                state("filling_provider")?,
                state("inner_layer_provider")?,
                state("alternate_inner_layer_provider")?,
                state("middle_layer_provider")?,
                state("outer_layer_provider")?,
            ],
            placements: listed
                .iter()
                .map(predicate::block_state)
                .collect::<Result<_, _>>()?,
            cannot_replace: holders("cannot_replace")?,
            invalid_blocks: holders("invalid_blocks")?,
            layers: [
                layer("filling", 1.7)?,
                layer("inner_layer", 2.2)?,
                layer("middle_layer", 3.2)?,
                layer("outer_layer", 4.2)?,
            ],
            crack_chance: within(crack, "generate_crack_chance", 0.0, 1.0, 1.0)?,
            crack_size: within(crack, "base_crack_size", 0.0, 5.0, 2.0)?,
            crack_offset: within(crack, "crack_point_offset", 0.0, 10.0, 2.0)? as i32,
            cluster_chance: chance("use_potential_placements_chance", 0.35)?,
            alternate_chance: chance("use_alternate_layer0_chance", 0.0)?,
            clusters_on_alternate_only: json["placements_require_layer0_alternate"]
                .as_bool()
                .unwrap_or(true),
            wall: provider("outer_wall_distance", 1, 20, [4, 5])?,
            points: provider("distribution_points", 1, 20, [3, 4])?,
            point_offset: provider("point_offset", 0, 10, [1, 2])?,
            offsets,
            noise_multiplier: chance("noise_multiplier", 0.05)?,
            threshold,
            noise: NoiseParameters::parity_of_one(-4).create(&mut LegacyRandom::new(seed)),
        })
    }

    pub(super) fn cost(&self) -> u64 {
        let width = u64::from(self.offsets[0].abs_diff(self.offsets[1])) + 1;
        let points = self.points.bounds()[1].clamp(1, 20) as u64;
        let providers = self.providers.iter().map(StateProvider::cost).max();
        // The points and the three of the crack, a block and its six neighbours.
        let block = points + 3 + 8 + providers.unwrap_or(0);
        (width * width * width).saturating_mul(block)
    }

    /// Fills a cube around the origin by how near each block is to a few points drawn
    /// around it, then grows the clusters. Nothing if too many points fall outside solid
    /// ground.
    pub(super) fn place<R: RandomSource>(
        &self,
        region: &mut Region<'_>,
        random: &mut R,
        origin: [i32; 3],
    ) -> bool {
        let Some(shape) = self.shape(region, random, origin) else {
            return false;
        };
        let mut clusters = Vec::new();
        let [first, last] = self.offsets;
        let width = last - first + 1;
        // `x` runs fastest, then `y`.
        for index in 0..width * width * width {
            let offset = [index % width, index / width % width, index / width / width];
            let at = offset_by(origin, offset.map(|step| first + step));
            match self.zone(&shape, at) {
                Some(Zone::Hollow) => self.lay(region, random, FILLING, at),
                Some(Zone::Crack) => self.tear(region, at),
                Some(Zone::Inner) => {
                    let other = chance(random, self.alternate_chance);
                    let provider = if other { ALTERNATE } else { INNER };
                    self.lay(region, random, provider, at);
                    let wanted = other || !self.clusters_on_alternate_only;
                    if wanted && chance(random, self.cluster_chance) {
                        clusters.push(at);
                    }
                }
                Some(Zone::Middle) => self.lay(region, random, MIDDLE, at),
                Some(Zone::Outer) => self.lay(region, random, OUTER, at),
                None => {}
            }
        }
        for at in clusters {
            self.grow(region, random, at);
        }
        true
    }

    /// What one geode draws before it writes: its points, its crack, and the nearness
    /// from which each zone starts.
    fn shape<R: RandomSource>(
        &self,
        region: &Region<'_>,
        random: &mut R,
        origin: [i32; 3],
    ) -> Option<Shape> {
        let count = self.points.sample(random);
        // More points make every shell, and the crack, reach further.
        let widening = f64::from(count) / f64::from(self.wall.bounds()[1]);
        let from = |layer: f64| 1.0 / layer.sqrt();
        let [hollow, inner, middle, outer] = self.layers;
        let crack_widening = if count > 3 { widening } else { 0.0 };
        let crack = from(self.crack_size + random.next_double() / 2.0 + crack_widening);
        let cracked = f64::from(random.next_float()) < self.crack_chance;

        let mut points = Vec::new();
        let mut bad_points = 0;
        for _ in 0..count {
            let at = offset_by(origin, [0; 3].map(|_| self.wall.sample(random)));
            let there = region.block(at);
            if there.air() || predicate::in_block_tag(&self.invalid_blocks, there) {
                bad_points += 1;
                if bad_points > self.threshold {
                    return None;
                }
            }
            points.push((at, self.point_offset.sample(random)));
        }
        let mut crack_points = Vec::new();
        if cracked {
            // A column of three, to one of four sides.
            let out = count * 2 + 1;
            let side = random.next_int_bounded(4) as usize;
            let [x, z] = [[out, 0], [0, out], [out, out], [0, 0]][side];
            let column = [7, 5, 1].map(|y| offset_by(origin, [x, y, z]));
            crack_points.extend(column.map(|at| (at, self.crack_offset)));
        }
        Some(Shape {
            points,
            crack_points,
            starts: [
                from(hollow),
                from(inner + widening),
                from(middle + widening),
                from(outer + widening),
            ],
            crack,
        })
    }

    /// The zone of a block, `None` beyond the geode.
    fn zone(&self, shape: &Shape, at: [i32; 3]) -> Option<Zone> {
        let [x, y, z] = at.map(f64::from);
        let noise = f64::from(self.noise.sample(x, y, z)) * self.noise_multiplier;
        // The sum of the inverse distances, the noise added once for each point.
        let nearness = |points: &[([i32; 3], i32)]| {
            points.iter().fold(0.0, |sum, &(to, offset)| {
                sum + (1.0 / (distance(at, to) + f64::from(offset)).sqrt() + noise)
            })
        };
        let near = nearness(&shape.points);
        let [hollow, inner, middle, outer] = shape.starts;
        Some(if near < outer {
            return None;
        } else if near >= hollow {
            Zone::Hollow
        } else if !shape.crack_points.is_empty() && nearness(&shape.crack_points) >= shape.crack {
            Zone::Crack
        } else if near >= inner {
            Zone::Inner
        } else if near >= middle {
            Zone::Middle
        } else {
            Zone::Outer
        })
    }

    /// Opens a block of the crack, and wakes the fluids around it.
    fn tear(&self, region: &mut Region<'_>, at: [i32; 3]) {
        self.set(region, at, Block::AIR.default_state());
        for (_, step) in STEPS {
            let next = offset_by(at, step);
            let fluid = region.block(next).fluid();
            if fluid != Fluid::EMPTY {
                region.schedule_fluid_tick(next, fluid);
            }
        }
    }

    /// One of the clusters, on the first side of `at` with room for it.
    fn grow<R: RandomSource>(&self, region: &mut Region<'_>, random: &mut R, at: [i32; 3]) {
        let index = random.next_int_bounded(self.placements.len() as i32) as usize;
        let mut cluster = self.placements[index];
        for (name, step) in STEPS {
            cluster = cluster.with_property("facing", name).unwrap_or(cluster);
            let next = offset_by(at, step);
            let there = region.block(next);
            let full = there.fluid_amount() == 8;
            let source = full && there.fluid() != Fluid::EMPTY && !there.fluid_falling();
            let wet = if source { "true" } else { "false" };
            cluster = cluster.with_property("waterlogged", wet).unwrap_or(cluster);
            if there.air() || there.block() == Block::WATER && full {
                self.set(region, next, cluster);
                return;
            }
        }
    }

    /// The block of one of the providers, drawn even where nothing may be replaced.
    fn lay<R: RandomSource>(
        &self,
        region: &mut Region<'_>,
        random: &mut R,
        provider: usize,
        at: [i32; 3],
    ) {
        let state = self.providers[provider].state(region, random, at);
        self.set(region, at, state);
    }

    fn set(&self, region: &mut Region<'_>, at: [i32; 3], state: BlockState) {
        if !predicate::in_block_tag(&self.cannot_replace, region.block(at)) {
            region.set_block(at, state, 2);
        }
    }
}

fn chance(random: &mut impl RandomSource, chance: f64) -> bool {
    f64::from(random.next_float()) < chance
}

/// The square of the distance between two blocks.
fn distance(a: [i32; 3], b: [i32; 3]) -> f64 {
    (0..3)
        .map(|axis| f64::from(a[axis].wrapping_sub(b[axis])).powi(2))
        .sum()
}
