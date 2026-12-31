//! `crevasse`: a winding crack in the ground, its bottom filled and its top covered
//! (`CrevasseFeature`): the water under brittle ice of the ice caves.

use std::collections::{BTreeMap, BTreeSet};

use blazerod_data::{Block, BlockState, Fluid};
use serde_json::Value;

use super::{
    HORIZONTAL, Level, Loader, invalid, offset_by, predicate::Predicate, state::StateProvider, step,
};
use crate::{density::LoadError, provider::IntProvider, random::RandomSource, region::Region};

/// Vanilla bounds neither how far a surface is looked for nor how deep a crack is;
/// its own are 8 and 10.
const MOST_DOWN: i32 = 64;

#[derive(Debug)]
pub struct Crevasse {
    width: u8,
    length: u8,
    footprint: usize,
    cursor_search: i32,
    column_search: i32,
    twistiness: f32,
    tapering: f32,
    turn: f32,
    depth: IntProvider,
    fill_depth: IntProvider,
    surface: StateProvider,
    fill: StateProvider,
    carvable: Predicate,
    barrier: Predicate,
}

/// A column of the crack: its surface, what that was, and how far under it is carved.
struct Column {
    y: i32,
    was: BlockState,
    depth: i32,
}

/// The columns by `x` and `z`, the order they are carved in.
type Columns = BTreeMap<[i32; 2], Column>;

impl Crevasse {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        let bad = |name: &str| invalid::<()>(format!("crevasse: invalid {name}")).unwrap_err();
        let whole = |name: &str, low: i64, high: i64| {
            let number = json[name].as_i64().filter(|n| (low..=high).contains(n));
            number.ok_or_else(|| bad(name))
        };
        let part = |name: &str, high: f32| {
            let number = json[name].as_f64().map(|n| n as f32);
            number
                .filter(|n| (0.0..=high).contains(n))
                .ok_or_else(|| bad(name))
        };
        let down = |name: &str| {
            let fits = |p: &IntProvider| p.bounds()[0] >= 1 && p.most() <= MOST_DOWN;
            IntProvider::from_json(&json[name])
                .filter(fits)
                .ok_or_else(|| bad(name))
        };
        let search = i64::from(MOST_DOWN);
        Ok(Self {
            width: whole("max_width", 2, 8)? as u8,
            length: whole("max_length", 4, 16)? as u8,
            footprint: whole("min_footprint", 1, 32)? as usize,
            cursor_search: whole("cursor_surface_search_range", 1, search)? as i32,
            column_search: whole("column_surface_search_range", 1, search)? as i32,
            twistiness: part("twistiness", 16.0)?,
            tapering: part("tapering", 1.0)?,
            turn: part("turn_factor", 1.0)?,
            depth: down("carve_depth")?,
            fill_depth: down("fill_depth")?,
            surface: StateProvider::from_json(&json["surface_block"], loader)?,
            fill: StateProvider::from_json(&json["fill_block"], loader)?,
            carvable: Predicate::from_json(&json["carvable_blocks"], loader)?,
            barrier: Predicate::from_json(&json["acceptable_barrier"], loader)?,
        })
    }

    pub(super) fn cost(&self) -> u64 {
        let across = 2 * u64::from(self.width.div_ceil(2)) + 1;
        let steps = 2 * u64::from(self.length / 2);
        let deep = self.depth.most() as u64;
        let test = self.carvable.cost().saturating_add(1);
        let search = |range: i32| (range as u64 + 2).saturating_mul(test);
        let column = search(self.column_search).saturating_add(deep.saturating_mul(test));
        let carve = self
            .barrier
            .cost()
            .saturating_add(self.fill.cost())
            .saturating_add(8);
        let cells = (across * across).saturating_mul(steps);
        let each = column.saturating_add((deep + 1).saturating_mul(carve.saturating_mul(4)));
        steps
            .saturating_mul(search(self.cursor_search))
            .saturating_add(cells.saturating_mul(each))
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let depth = self.depth.sample(random);
        if origin[1] <= region.min_y().saturating_add(depth) {
            return false;
        }
        let yaw = random.next_float() * std::f32::consts::TAU;
        let fill_depth = self.fill_depth.sample(random);
        let mut columns = Columns::new();
        for half in [0.0, std::f32::consts::PI] {
            self.branch(&mut columns, region, random, origin, depth, yaw + half);
        }
        let mut columns = connected(columns, [origin[0], origin[2]]);
        if columns.len() < self.footprint {
            return false;
        }
        let lowest = columns.values().map(|column| column.y).min().unwrap_or(0);
        let level = (origin[1] - fill_depth).min(lowest - 1);
        let order: Vec<[i32; 2]> = columns.keys().copied().collect();
        for at in order {
            self.carve(&mut columns, region, random, at, level);
        }
        true
    }

    /// The columns along one half of the crack, which turns as it goes and narrows.
    fn branch(
        &self,
        columns: &mut Columns,
        region: &Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        depth: i32,
        mut yaw: f32,
    ) {
        let [mut x, mut z] = [f64::from(origin[0]), f64::from(origin[2])];
        let mut height = origin[1];
        let mut acceleration = 0.0_f32;
        let length = self.length / 2;
        for along in 0..length {
            x += pxfm::f_cos(f64::from(yaw));
            z += pxfm::f_sin(f64::from(yaw));
            let direction = random.next_gaussian() as f32;
            let magnitude = random.next_float();
            acceleration = acceleration * 0.5 + direction * magnitude * self.twistiness;
            yaw += acceleration * self.turn;
            let [at_x, at_z] = [x, z].map(|v| v.floor() as i32);
            let cursor = [at_x, height, at_z];
            let Some((y, _)) = self.surface_at(region, cursor, self.cursor_search) else {
                continue;
            };
            let taper = 1.0 - f32::from(along) / f32::from(length) * self.tapering;
            let radius = f32::from(self.width) * 0.5 * taper;
            let deepest = (depth as f32 * taper) as i32;
            let reach = radius.ceil() as i32;
            for dx in -reach..=reach {
                for dz in -reach..=reach {
                    let key = [at_x + dx, at_z + dz];
                    if (dx * dx + dz * dz) as f32 > radius * radius || columns.contains_key(&key) {
                        continue;
                    }
                    let start = [key[0], y, key[1]];
                    let Some((top, was)) = self.surface_at(region, start, self.column_search)
                    else {
                        continue;
                    };
                    let mut carved = 1;
                    while carved < deepest
                        && self.carvable.test(region, [key[0], top - carved, key[1]])
                    {
                        carved += 1;
                    }
                    let column = Column {
                        y: top,
                        was,
                        depth: carved - 1,
                    };
                    columns.insert(key, column);
                }
            }
            height = y;
        }
    }

    /// The first block which may be carved under air, from half the range above `near`
    /// down through the range.
    fn surface_at(
        &self,
        region: &Region<'_>,
        near: [i32; 3],
        range: i32,
    ) -> Option<(i32, BlockState)> {
        let [x, y, z] = near;
        let top = y + range / 2;
        let lowest = region.min_y().max(top - range);
        let mut open = region.block([x, top + 1, z]).air();
        for y in (lowest..=top).rev() {
            let state = region.block([x, y, z]);
            if open && self.carvable.test(region, [x, y, z]) {
                return Some((y, state));
            }
            open = state.air();
        }
        None
    }

    /// Carves one column from its surface down, up to where a fluid would run out, and
    /// closes what would let the fill out.
    fn carve(
        &self,
        columns: &mut Columns,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        at: [i32; 2],
        level: i32,
    ) {
        let Some(column) = columns.get(&at) else {
            return;
        };
        let (top, was) = (column.y, column.was);
        let bottom = top - column.depth;
        let mut carved = false;
        for y in (bottom..=top).rev() {
            let pos = [at[0], y, at[1]];
            let fill = self.fill.optional(region, random, pos);
            let fill = fill.filter(|_| y <= level);
            let wet = |side| region.block(step(pos, side)).fluid() != Fluid::EMPTY;
            if fill.is_none() && HORIZONTAL.into_iter().any(wet) {
                break;
            }
            let state = fill.unwrap_or_else(|| Block::AIR.default_state());
            for side in HORIZONTAL {
                let beside = step(pos, side);
                if self.barrier.test(region, beside) {
                    continue;
                }
                let neighbour = columns.get(&[beside[0], beside[2]]);
                let carved_too = neighbour.is_some_and(|n| (n.y - n.depth..=n.y).contains(&y));
                if !carved_too && region.block(beside).block() != state.block() {
                    region.set_block(beside, was, 2);
                }
            }
            region.set_block(pos, state, 2);
            if fill.is_some() && y == bottom {
                let below = offset_by(pos, [0, -1, 0]);
                if !self.barrier.test(region, below) && region.block(below).block() != state.block()
                {
                    region.set_block(below, was, 2);
                }
            }
            carved = true;
        }
        if carved {
            let pos = [at[0], top, at[1]];
            if let Some(cover) = self.surface.optional(region, random, pos) {
                region.set_block(pos, cover, 2);
            }
        }
    }
}

/// The columns reached from that of the origin through columns none of whose neighbours
/// is more than a block higher or lower.
fn connected(mut columns: Columns, origin: [i32; 2]) -> Columns {
    let beside = |[x, z]: [i32; 2]| [[x, z - 1], [x + 1, z], [x, z + 1], [x - 1, z]];
    let level = |at: [i32; 2]| {
        let Some(column) = columns.get(&at) else {
            return false;
        };
        let near = beside(at).into_iter().filter_map(|n| columns.get(&n));
        near.into_iter().all(|n| (column.y - n.y).abs() <= 1)
    };
    let mut kept = BTreeSet::new();
    let mut next = Vec::from([origin]);
    while let Some(at) = next.pop() {
        if level(at) && kept.insert(at) {
            next.extend(beside(at));
        }
    }
    columns.retain(|at, _| kept.contains(at));
    columns
}
