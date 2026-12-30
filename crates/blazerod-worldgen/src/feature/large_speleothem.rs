//! `large_speleothem`: a great stalactite and stalagmite in a tall cave, round in section,
//! set back into the rock and leaning with a wind.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{Heightmap, Level, invalid, predicate};
use crate::{
    density::LoadError,
    mth,
    provider::{FloatProvider, IntProvider},
    random::RandomSource,
    region::Region,
};

fn bad<T>(name: &str) -> Result<T, LoadError> {
    invalid(format!("large_speleothem: invalid {name}"))
}

#[derive(Debug)]
pub struct LargeSpeleothem {
    base: BlockState,
    replaceable: Vec<u16>,
    ground: &'static [u16],
    /// How far up and down the floor and ceiling are looked for.
    search: i32,
    radius: IntProvider,
    height_scale: FloatProvider,
    radius_ratio: f32,
    /// Of the one which hangs and of the one which stands.
    bluntness: [FloatProvider; 2],
    wind: FloatProvider,
    wind_radius: i32,
    wind_bluntness: f32,
}

/// One of the two, from its root against the rock towards its tip.
struct Cone {
    root: [i32; 3],
    /// Upwards or downwards.
    towards: i32,
    radius: i32,
    bluntness: f64,
    scale: f64,
}

impl Cone {
    /// Its length at `distance` from the axis.
    fn height(&self, distance: f32) -> i32 {
        height(distance.into(), self.radius, self.scale, self.bluntness)
    }
}

/// The shape of both: long at the axis, nothing at the rim.
fn height(distance: f64, radius: i32, scale: f64, bluntness: f64) -> i32 {
    let radius = f64::from(radius);
    let share = distance.max(bluntness) / radius * 0.384;
    let curve = 0.75 * pxfm::f_pow(share, 1.333_333_333_333_333_3)
        - pxfm::f_pow(share, 0.666_666_666_666_666_6)
        - 0.333_333_333_333_333_3 * pxfm::f_log(share);
    ((scale * curve).max(0.0) / 0.384 * radius) as i32
}

/// The sideways shift of each height, which grows away from that of the origin.
struct Wind {
    origin: i32,
    speed: [f64; 2],
    most: i32,
}

impl Wind {
    fn shift(&self, [x, y, z]: [i32; 3]) -> [i32; 3] {
        let away = f64::from(self.origin.wrapping_sub(y));
        let [dx, dz] = self.speed.map(|speed| {
            let shift = (speed * away).floor() as i32;
            shift.clamp(-self.most, self.most)
        });
        [x.wrapping_add(dx), y, z.wrapping_add(dz)]
    }
}

/// Air, water or lava.
fn hollow(state: BlockState) -> bool {
    open(state) || state.block() == Block::LAVA
}

/// Air or water.
fn open(state: BlockState) -> bool {
    state.air() || state.block() == Block::WATER
}

impl LargeSpeleothem {
    pub(super) fn from_json(json: &Value) -> Result<Self, LoadError> {
        let whole = |name: &str, default: Option<i64>, least: i64, most: i64| {
            let value = match &json[name] {
                Value::Null => default,
                value => value.as_i64(),
            };
            let number = value.filter(|n| (least..=most).contains(n));
            match number.and_then(|n| i32::try_from(n).ok()) {
                Some(number) => Ok(number),
                None => bad(name),
            }
        };
        let within = |name: &str, least: f32, most: f32| {
            let fits = |p: &FloatProvider| p.bounds()[0] >= least && p.most() <= most;
            match FloatProvider::from_json(&json[name]).filter(fits) {
                Some(provider) => Ok(provider),
                None => bad(name),
            }
        };
        let number = |name: &str, least: f32, most: f32| {
            let number = json[name].as_f64().map(|n| n as f32);
            match number.filter(|n| (least..=most).contains(n)) {
                Some(number) => Ok(number),
                None => bad(name),
            }
        };
        let fits = |p: &IntProvider| p.bounds()[0] >= 1 && p.most() <= 16;
        let Some(radius) = IntProvider::from_json(&json["column_radius"]).filter(fits) else {
            return bad("column_radius");
        };
        let by_name = |name: &str| Block::from_name(name).map(Block::id);
        Ok(Self {
            base: predicate::block_state(&json["base_block"])?
                .block()
                .default_state(),
            replaceable: predicate::holders(
                &json["replaceable_blocks"],
                "minecraft:block",
                by_name,
            )?,
            ground: predicate::tag("minecraft:block", "minecraft:base_stone_overworld")?,
            search: whole("floor_to_ceiling_search_range", Some(30), 1, 512)?,
            radius,
            height_scale: within("height_scale", 0.0, 20.0)?,
            radius_ratio: number("max_column_radius_to_cave_height_ratio", 0.1, 1.0)?,
            bluntness: [
                within("stalactite_bluntness", 0.1, 10.0)?,
                within("stalagmite_bluntness", 0.1, 10.0)?,
            ],
            wind: within("wind_speed", 0.0, 2.0)?,
            wind_radius: whole("min_radius_for_wind", None, 0, 100)?,
            wind_bluntness: number("min_bluntness_for_wind", 0.0, 5.0)?,
        })
    }

    /// The scan, the settling of the roots and the two cones, each as tall as the widest,
    /// bluntest and longest can be.
    pub(super) fn cost(&self) -> u64 {
        let radius = self.radius.most().clamp(1, 16);
        let bluntness = self.bluntness.iter().map(|b| b.bounds()[0]);
        let sharpest = bluntness.fold(f32::INFINITY, f32::min);
        let scale = f64::from(self.height_scale.most());
        let tallest = height(0.0, radius, scale, sharpest.into());
        let side = 2 * u64::from(radius.unsigned_abs()) + 1;
        let cones = 2 * side * side * u64::from(tallest.unsigned_abs());
        2 * u64::from(self.search.unsigned_abs()) + 2_000 + cones
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let Some([floor, ceiling]) = self.scan(region, origin) else {
            return false;
        };
        let room = ceiling - floor - 1;
        if room < 4 {
            return false;
        }
        let [least, most] = [self.radius.bounds()[0], self.radius.most()];
        let most = ((room as f32 * self.radius_ratio) as i32).clamp(least, most);
        let radius = least + random.next_int_bounded(most - least + 1);
        let [x, y, z] = origin;
        let mut cones: Vec<Cone> = [(ceiling - 1, -1), (floor + 1, 1)]
            .into_iter()
            .zip(&self.bluntness)
            .map(|((root, towards), bluntness)| Cone {
                root: [x, root, z],
                towards,
                radius,
                bluntness: bluntness.sample(random).into(),
                scale: self.height_scale.sample(random).into(),
            })
            .collect();
        let leans = cones.iter().all(|cone| {
            cone.radius >= self.wind_radius && cone.bluntness >= f64::from(self.wind_bluntness)
        });
        let mut wind = Wind {
            origin: y,
            speed: [0.0; 2],
            most: 0,
        };
        if leans {
            let speed = self.wind.sample(random);
            let angle = random.next_float() * std::f32::consts::PI;
            wind.speed = [mth::cos(angle), mth::sin(angle)].map(|v| f64::from(v * speed));
            wind.most = 16 - radius;
        }
        // Both settle before either is built.
        let settled: Vec<bool> = cones
            .iter_mut()
            .map(|cone| settle(region, cone, &wind))
            .collect();
        for (cone, settled) in cones.iter().zip(settled) {
            if settled {
                self.build(region, random, cone, &wind);
            }
        }
        true
    }

    /// The floor and ceiling around `pos`: the first block out of air and water each way,
    /// if it is one a cone may stand on, or lava. Both are `pos` itself if it is neither.
    fn scan(&self, region: &Region<'_>, [x, y, z]: [i32; 3]) -> Option<[i32; 2]> {
        let at = |y| region.block([x, y, z]);
        let [floor, ceiling] = [-1, 1].map(|towards| {
            let mut end = y;
            for _ in 1..self.search {
                if !open(at(end)) {
                    break;
                }
                end += towards;
            }
            let block = at(end).block();
            let holds = block == self.base.block()
                || self.replaceable.contains(&block.id())
                || block == Block::LAVA;
            holds.then_some(end)
        });
        Some([floor?, ceiling?])
    }

    fn build(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        cone: &Cone,
        wind: &Wind,
    ) {
        let [x, y, z] = cone.root;
        for dx in -cone.radius..=cone.radius {
            for dz in -cone.radius..=cone.radius {
                let distance = f64::from(dx * dx + dz * dz).sqrt() as f32;
                // A bluntness over the radius leaves a height beyond the rim.
                if distance > cone.radius as f32 {
                    continue;
                }
                let mut length = cone.height(distance);
                if length <= 0 {
                    continue;
                }
                if f64::from(random.next_float()) < 0.2 {
                    let share = random.next_float() * (1.0 - 0.8) + 0.8;
                    length = (length as f32 * share) as i32;
                }
                let [x, z] = [x.wrapping_add(dx), z.wrapping_add(dz)];
                // A stalagmite stays under the ground of the world.
                let top = if cone.towards > 0 {
                    region.height(Heightmap::WorldSurfaceWg, x, z)
                } else {
                    i32::MAX
                };
                let (mut pos_y, mut out) = (y, false);
                for _ in 0..length {
                    if pos_y >= top {
                        break;
                    }
                    let at = wind.shift([x, pos_y, z]);
                    let there = region.block(at);
                    if hollow(there) {
                        out = true;
                        region.set_block(at, self.base, 2);
                    } else if out && self.ground.contains(&there.block().id()) {
                        break;
                    }
                    pos_y += cone.towards;
                }
            }
        }
    }
}

/// Moves the root back into the rock, halving the radius until a circle of it is buried.
fn settle(region: &Region<'_>, cone: &mut Cone, wind: &Wind) -> bool {
    while cone.radius > 1 {
        let mut root = cone.root;
        for _ in 0..cone.height(0.0).min(10) {
            if region.block(root).block() == Block::LAVA {
                return false;
            }
            if buried(region, wind.shift(root), cone.radius) {
                cone.root = root;
                return true;
            }
            root[1] -= cone.towards;
        }
        cone.radius /= 2;
    }
    false
}

/// Whether the centre and a ring of `radius` around it are all in rock.
fn buried(region: &Region<'_>, [x, y, z]: [i32; 3], radius: i32) -> bool {
    if hollow(region.block([x, y, z])) {
        return false;
    }
    let step = 6.0 / radius as f32;
    let mut angle = 0.0_f32;
    while angle < std::f32::consts::TAU {
        let dx = (mth::cos(angle) * radius as f32) as i32;
        let dz = (mth::sin(angle) * radius as f32) as i32;
        if hollow(region.block([x.wrapping_add(dx), y, z.wrapping_add(dz)])) {
            return false;
        }
        angle += step;
    }
    true
}
