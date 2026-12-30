//! `speleothem` and `speleothem_cluster`: stalactites and stalagmites, alone or in a
//! patch over the floor and ceiling of a cave, with the block they grow from around them.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{Level, invalid, offset_by, predicate, survival};
use crate::{
    density::LoadError,
    provider::{FloatProvider, IntProvider, normal},
    random::RandomSource,
    region::Region,
};

/// Down, up, north, south, west, east, as `Direction` numbers them.
const DOWN: usize = 0;
const UP: usize = 1;
/// North, east, south, west.
const HORIZONTAL: [usize; 4] = [2, 5, 3, 4];

fn bad<T>(name: &str) -> Result<T, LoadError> {
    invalid(format!("speleothem: invalid {name}"))
}

/// What the columns are made of.
#[derive(Debug)]
struct Stone {
    base: BlockState,
    pointed: BlockState,
    replaceable: Vec<u16>,
    water: &'static [u16],
    /// Whether the first block of a column is marked as hanging.
    attached: bool,
}

impl Stone {
    fn from_json(json: &Value) -> Result<Self, LoadError> {
        let block = |name: &str| Ok(predicate::block_state(&json[name])?.block());
        let pointed = block("pointed_block")?.default_state();
        let has = |property: &str, value| pointed.with_property(property, value).is_some();
        if !has("vertical_direction", "up") || !has("thickness", "tip") {
            return bad("pointed_block");
        }
        let by_name = |name: &str| Block::from_name(name).map(Block::id);
        Ok(Self {
            base: block("base_block")?.default_state(),
            pointed,
            replaceable: predicate::holders(
                &json["replaceable_blocks"],
                "minecraft:block",
                by_name,
            )?,
            water: predicate::tag("minecraft:fluid", "minecraft:water")?,
            attached: false,
        })
    }

    fn replaces(&self, state: BlockState) -> bool {
        self.replaceable.contains(&state.block().id())
    }

    /// Whether a column may stand on `state`.
    fn holds(&self, state: BlockState) -> bool {
        state.block() == self.base.block() || self.replaces(state)
    }

    /// Turns the block at `pos` into the base block if it may be replaced.
    fn cover(&self, region: &mut Region<'_>, pos: [i32; 3]) -> bool {
        let replaced = self.replaces(region.block(pos));
        if replaced {
            region.set_block(pos, self.base, 2);
        }
        replaced
    }

    /// A column of `height` blocks from `start` towards `tip`, if something holds it.
    fn grow(
        &self,
        region: &mut Region<'_>,
        start: [i32; 3],
        tip: usize,
        height: i32,
        merged: bool,
    ) {
        if !self.holds(region.block(step(start, tip ^ 1))) {
            return;
        }
        let towards = survival::STEPS[tip].0;
        let mut pos = start;
        for left in (1..=height).rev() {
            let thickness = match left {
                1 if merged => "tip_merge",
                1 => "tip",
                2 => "frustum",
                _ if left == height => "base",
                _ => "middle",
            };
            let wet = self.water.contains(&region.block(pos).fluid().id());
            let mut state = set(self.pointed, "vertical_direction", towards);
            state = set(state, "thickness", thickness);
            state = set(state, "waterlogged", if wet { "true" } else { "false" });
            if self.attached && left == height {
                state = set(state, "attached", "true");
            }
            region.set_block(pos, state, 2);
            pos = step(pos, tip);
        }
    }
}

fn set(state: BlockState, property: &str, value: &str) -> BlockState {
    state.with_property(property, value).unwrap_or(state)
}

fn step(pos: [i32; 3], direction: usize) -> [i32; 3] {
    offset_by(pos, survival::STEPS[direction].1)
}

fn open(state: BlockState) -> bool {
    state.air() || state.block() == Block::WATER
}

#[derive(Debug)]
pub struct Single {
    stone: Stone,
    taller: f32,
    /// Of the base block spreading one, two and three blocks to a side.
    spread: [f32; 3],
}

impl Single {
    pub(super) fn from_json(json: &Value) -> Result<Self, LoadError> {
        let chance = |name: &str, default: f32| match &json[name] {
            Value::Null => Ok(default),
            value => match value.as_f64().filter(|c| (0.0..=1.0).contains(c)) {
                Some(chance) => Ok(chance as f32),
                None => bad(name),
            },
        };
        Ok(Self {
            stone: Stone::from_json(json)?,
            taller: chance("chance_of_taller_generation", 0.2)?,
            spread: [
                chance("chance_of_directional_spread", 0.7)?,
                chance("chance_of_spread_radius2", 0.5)?,
                chance("chance_of_spread_radius3", 0.5)?,
            ],
        })
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let held = |towards| self.stone.holds(region.block(step(origin, towards)));
        let tip = match (held(UP), held(DOWN)) {
            (true, true) if random.next_bool() => DOWN,
            (true, true) => UP,
            (true, false) => DOWN,
            (false, true) => UP,
            (false, false) => return false,
        };
        self.patch(region, random, step(origin, tip ^ 1));
        let room = random.next_float() < self.taller && open(region.block(step(origin, tip)));
        self.stone
            .grow(region, origin, tip, 1 + i32::from(room), false);
        true
    }

    /// The base block on the root and on a few blocks around it.
    fn patch(&self, region: &mut Region<'_>, random: &mut impl RandomSource, root: [i32; 3]) {
        self.stone.cover(region, root);
        for side in HORIZONTAL {
            if random.next_float() > self.spread[0] {
                continue;
            }
            let mut at = step(root, side);
            self.stone.cover(region, at);
            for chance in [self.spread[1], self.spread[2]] {
                if random.next_float() > chance {
                    break;
                }
                at = step(at, random.next_int_bounded(6) as usize);
                self.stone.cover(region, at);
            }
        }
    }
}

#[derive(Debug)]
pub struct Cluster {
    stone: Stone,
    /// How far up and down the floor and ceiling are looked for.
    search: i32,
    height: IntProvider,
    radius: IntProvider,
    height_difference: i32,
    deviation: i32,
    layer: IntProvider,
    density: FloatProvider,
    wetness: FloatProvider,
    chance_at_edge: f32,
    edge_distance: i32,
    center_distance: i32,
    /// Whether columns stand on the floor, and whether they hang from the ceiling.
    sides: [bool; 2],
    /// Whether a column may stand in water.
    in_water: bool,
    ground: &'static [u16],
}

/// A column of the cluster: how far it is from the middle, and what was drawn for all.
#[derive(Clone, Copy)]
struct Draw {
    offset: [i32; 2],
    wetness: f32,
    chance: f32,
    height: i32,
    density: f32,
}

impl Cluster {
    pub(super) fn from_json(json: &Value) -> Result<Self, LoadError> {
        let whole = |name: &str, least: i64, most: i64| {
            let number = json[name].as_i64().filter(|n| (least..=most).contains(n));
            match number.and_then(|n| i32::try_from(n).ok()) {
                Some(number) => Ok(number),
                None => bad(name),
            }
        };
        let count = |name: &str, least: i32| {
            let fits = |p: &IntProvider| p.bounds()[0] >= least && p.most() <= 128;
            match IntProvider::from_json(&json[name]).filter(fits) {
                Some(provider) => Ok(provider),
                None => bad(name),
            }
        };
        let share = |name: &str| {
            let fits = |p: &FloatProvider| p.bounds()[0] >= 0.0 && p.most() <= 2.0;
            match FloatProvider::from_json(&json[name]).filter(fits) {
                Some(provider) => Ok(provider),
                None => bad(name),
            }
        };
        let chance = &json["chance_of_speleothem_at_max_distance_from_center"];
        let Some(chance) = chance.as_f64().filter(|c| (0.0..=1.0).contains(c)) else {
            return bad("chance_of_speleothem_at_max_distance_from_center");
        };
        let mut stone = Stone::from_json(json)?;
        let (mut sides, mut in_water) = ([true; 2], true);
        let options = &json["placement_options"];
        if !options.is_null() {
            sides = match options["placement_mode"].as_str() {
                Some("floor_and_ceiling") => [true, true],
                Some("floor_only") => [true, false],
                Some("ceiling_only") => [false, true],
                _ => return bad("placement_mode"),
            };
            stone.attached = match options["base_block_transformer"].as_str() {
                Some("none") => false,
                Some("set_attached") => true,
                _ => return bad("base_block_transformer"),
            };
            let Some(allowed) = options["allow_water_placement"].as_bool() else {
                return bad("allow_water_placement");
            };
            in_water = allowed;
        }
        Ok(Self {
            stone,
            search: whole("floor_to_ceiling_search_range", 1, 512)?,
            height: count("height", 1)?,
            radius: count("radius", 1)?,
            height_difference: whole("max_stalagmite_stalactite_height_diff", 0, 64)?,
            deviation: whole("height_deviation", 1, 64)?,
            layer: count("speleothem_block_layer_thickness", 0)?,
            density: share("density")?,
            wetness: share("wetness")?,
            chance_at_edge: chance as f32,
            edge_distance: whole(
                "max_distance_from_edge_affecting_chance_of_speleothem",
                1,
                64,
            )?,
            center_distance: whole("max_distance_from_center_affecting_height_bias", 1, 64)?,
            sides,
            in_water,
            ground: predicate::tag("minecraft:block", "minecraft:base_stone_overworld")?,
        })
    }

    /// Each column is looked at up and down, then covered and grown at both ends.
    pub(super) fn cost(&self) -> u64 {
        let most = |provider: &IntProvider| u64::from(provider.most().max(0).unsigned_abs());
        let side = 2 * most(&self.radius) + 1;
        let tallest = most(&self.height) + u64::from(self.height_difference.unsigned_abs());
        let column =
            2 * u64::from(self.search.unsigned_abs()) + 2 * most(&self.layer) + 4 * tallest + 16;
        side.saturating_mul(side).saturating_mul(column)
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        if !open(region.block(origin)) {
            return false;
        }
        let height = self.height.sample(random);
        let wetness = self.wetness.sample(random);
        let density = self.density.sample(random);
        let [x_radius, z_radius] = [(); 2].map(|()| self.radius.sample(random));
        for dx in -x_radius..=x_radius {
            for dz in -z_radius..=z_radius {
                let from_edge = (x_radius - dx.abs()).min(z_radius - dz.abs());
                let near = from_edge as f32 / self.edge_distance as f32;
                let draw = Draw {
                    offset: [dx, dz],
                    wetness,
                    chance: blend(near, self.chance_at_edge, 1.0),
                    height,
                    density,
                };
                let at = offset_by(origin, [dx, 0, dz]);
                self.column(region, random, at, draw);
            }
        }
        true
    }

    /// Whether a column may take the place of `state`.
    fn room(&self, state: BlockState) -> bool {
        if self.in_water {
            open(state)
        } else {
            state.air()
        }
    }

    /// The floor and ceiling of the hollow around `pos`, `None` if `pos` is not in one.
    fn scan(&self, region: &Region<'_>, [x, y, z]: [i32; 3]) -> Option<[Option<i32>; 2]> {
        let at = |y| region.block([x, y, z]);
        if !self.room(at(y)) {
            return None;
        }
        Some([-1, 1].map(|towards| {
            let mut end = y;
            for _ in 1..self.search {
                if !self.room(at(end)) {
                    break;
                }
                end += towards;
            }
            (!open(at(end))).then_some(end)
        }))
    }

    /// Whether the block of the floor may turn into water which stays where it is.
    fn pool(&self, region: &Region<'_>, pos: [i32; 3]) -> bool {
        let wet = |state: BlockState| self.stone.water.contains(&state.fluid().id());
        let there = region.block(pos).block();
        let own = [
            Block::WATER,
            self.stone.base.block(),
            self.stone.pointed.block(),
        ];
        if own.contains(&there) || wet(region.block(step(pos, UP))) {
            return false;
        }
        HORIZONTAL.into_iter().chain([DOWN]).all(|side| {
            let state = region.block(step(pos, side));
            self.ground.contains(&state.block().id()) || wet(state)
        })
    }

    /// How long a column is at this distance from the middle, at most `most`.
    fn length(&self, random: &mut impl RandomSource, draw: Draw, most: i32) -> i32 {
        if random.next_float() > draw.density {
            return 0;
        }
        let distance = draw.offset[0].abs() + draw.offset[1].abs();
        let near = f64::from(distance) / f64::from(self.center_distance);
        let start = f64::from(most) / 2.0;
        let mean = if near < 0.0 {
            start
        } else if near > 1.0 {
            0.0
        } else {
            start + near * (0.0 - start)
        };
        let shape = [mean as f32, self.deviation as f32, 0.0, most as f32];
        normal(random, shape) as i32
    }

    fn column(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        pos: [i32; 3],
        draw: Draw,
    ) {
        let Some(found) = self.scan(region, pos) else {
            return;
        };
        // The height of the hollow, before a side is left out or a pool dug.
        let hollow = found[0].zip(found[1]).map(|(low, high)| high - low - 1);
        let [mut floor, ceiling] = [0, 1].map(|side| found[side].filter(|_| self.sides[side]));
        if floor.is_none() && ceiling.is_none() {
            return;
        }
        let [x, _, z] = pos;
        let at = |y| [x, y, z];
        if random.next_float() < draw.wetness
            && let Some(low) = floor
            && self.pool(region, at(low))
        {
            floor = Some(low - 1);
            region.set_block(at(low), Block::WATER.default_state(), 2);
        }
        // Between floor and ceiling a column is as long as the cluster; else no longer
        // than the hollow.
        let both = self.sides == [true; 2];
        let limit = match hollow {
            Some(hollow) if !both => draw.height.min(hollow),
            _ => draw.height,
        };
        let lava = |region: &Region<'_>, y| region.block(at(y)).block() == Block::LAVA;

        let mut hanging = 0;
        let wanted = random.next_double() < f64::from(draw.chance);
        if let Some(top) = ceiling.filter(|&top| wanted && !lava(region, top)) {
            self.layer(region, random, at(top), UP);
            let limit = match floor {
                Some(low) if both => draw.height.min(top - low),
                _ => limit,
            };
            hanging = self.length(random, draw, limit);
        }
        let mut standing = 0;
        let wanted = random.next_double() < f64::from(draw.chance);
        if let Some(low) = floor.filter(|&low| wanted && !lava(region, low)) {
            self.layer(region, random, at(low), DOWN);
            standing = if ceiling.is_some() {
                let range = 2 * self.height_difference + 1;
                let difference = random.next_int_bounded(range) - self.height_difference;
                (hanging + difference).max(0)
            } else {
                self.length(random, draw, limit)
            };
        }
        // Columns which would meet are cut where a draw says.
        if let (Some(low), Some(top)) = (floor, ceiling)
            && top - hanging <= low + standing
        {
            let lowest = (top - hanging).max(low + 1);
            let highest = (low + standing).min(top - 1);
            let bottom = lowest + random.next_int_bounded(highest + 2 - lowest);
            [hanging, standing] = [top - bottom, bottom - 1 - low];
        }
        let free = |region: &Region<'_>, from: i32, towards: i32, wanted: i32| {
            let mut free = 0;
            while free < wanted && self.room(region.block(at(from + towards * free))) {
                free += 1;
            }
            free
        };
        if let Some(top) = ceiling {
            hanging = free(region, top - 1, -1, hanging);
        }
        if let Some(low) = floor {
            standing = free(region, low + 1, 1, standing);
        }
        let merge = random.next_bool()
            && hanging > 0
            && standing > 0
            && floor
                .zip(ceiling)
                .is_some_and(|(low, top)| hanging + standing == top - low - 1);
        if let Some(top) = ceiling {
            self.stone.grow(region, at(top - 1), DOWN, hanging, merge);
        }
        if let Some(low) = floor {
            self.stone.grow(region, at(low + 1), UP, standing, merge);
        }
    }

    /// The base block into the floor or ceiling, as deep as a draw says.
    fn layer(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        mut pos: [i32; 3],
        deeper: usize,
    ) {
        for _ in 0..self.layer.sample(random) {
            if !self.stone.cover(region, pos) {
                return;
            }
            pos = step(pos, deeper);
        }
    }
}

/// From `from` to `to` as `near` goes from nought to one.
fn blend(near: f32, from: f32, to: f32) -> f32 {
    if near < 0.0 {
        from
    } else if near > 1.0 {
        to
    } else {
        from + near * (to - from)
    }
}
