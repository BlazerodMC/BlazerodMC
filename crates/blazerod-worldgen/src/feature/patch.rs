//! `vegetation_patch` (`VegetationPatchFeature`): a floor or a ceiling of one block, spread
//! around the origin over what it may replace, with a feature here and there on it.
//! `waterlogged_vegetation_patch` turns the top of it into a pool where it holds water.

use std::sync::Arc;

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{
    Level, Loader, Nested, invalid, offset_by, predicate,
    state::StateProvider,
    survival::{FULL, STEPS, sturdy},
};
use crate::{density::LoadError, provider::IntProvider, random::RandomSource, region::Region};

/// The greatest half width accepted, before the one vanilla adds; its own patches use at
/// most 7.
const MOST_RADIUS: i32 = 64;

fn bad<T>(name: &str) -> Result<T, LoadError> {
    invalid(format!("vegetation_patch: invalid {name}"))
}

#[derive(Debug)]
pub struct VegetationPatch {
    replaceable: Vec<u16>,
    ground: StateProvider,
    vegetation: Arc<Nested>,
    /// Towards the surface: down to a floor, up to a ceiling.
    inwards: i32,
    depth: IntProvider,
    deeper: f32,
    range: i32,
    chance: f32,
    radius: IntProvider,
    edge: f32,
    /// Whether the places which are walled in become water.
    pool: bool,
}

impl VegetationPatch {
    pub(super) fn from_json(
        json: &Value,
        loader: &mut Loader,
        pool: bool,
    ) -> Result<Self, LoadError> {
        let chance = |name: &str| match json[name].as_f64() {
            Some(chance) if (0.0..=1.0).contains(&chance) => Ok(chance as f32),
            _ => bad(name),
        };
        let provider = |name: &str, least: i32, most: i32| {
            let within = |p: &IntProvider| p.bounds()[0] >= least && p.bounds()[1] <= most;
            match IntProvider::from_json(&json[name]).filter(within) {
                Some(provider) => Ok(provider),
                None => bad(name),
            }
        };
        let inwards = match json["surface"].as_str() {
            Some("floor") => -1,
            Some("ceiling") => 1,
            _ => return bad("surface"),
        };
        let range = json["vertical_range"].as_i64();
        let Some(range) = range.filter(|range| (1..=256).contains(range)) else {
            return bad("vertical_range");
        };
        let block = |name: &str| Block::from_name(name).map(Block::id);
        let mut replaceable = predicate::holders(&json["replaceable"], "minecraft:block", block)?;
        replaceable.sort_unstable();
        Ok(Self {
            replaceable,
            ground: StateProvider::from_json(&json["ground_state"], loader)?,
            vegetation: loader.nested(&json["vegetation_feature"])?,
            inwards,
            depth: provider("depth", 1, 128)?,
            deeper: chance("extra_bottom_block_chance")?,
            range: range as i32,
            chance: chance("vegetation_chance")?,
            radius: provider("xz_radius", 0, MOST_RADIUS)?,
            edge: chance("extra_edge_column_chance")?,
            pool,
        })
    }

    pub(super) fn cost(&self) -> u64 {
        let width = 2 * (self.radius.bounds()[1].clamp(0, MOST_RADIUS) as u64 + 1) + 1;
        let ground = (self.ground.cost() + 1).saturating_mul(self.depth.bounds()[1] as u64 + 1);
        let column = (2 * self.range as u64)
            .saturating_add(ground)
            // The sides and the floor of a place in a pool.
            .saturating_add(if self.pool { 8 } else { 0 })
            .saturating_add(self.vegetation.work());
        column.saturating_mul(width * width)
    }

    pub(super) fn depth(&self) -> u32 {
        self.vegetation.depth() + 1
    }

    pub(super) fn place<R: RandomSource>(
        &self,
        region: &mut Region<'_>,
        random: &mut R,
        origin: [i32; 3],
    ) -> bool {
        let across = self.radius.sample(random) + 1;
        let along = self.radius.sample(random) + 1;
        let mut surface = Vec::new();
        for dx in -across..=across {
            for dz in -along..=along {
                let [at_x, at_z] = [dx == -across || dx == across, dz == -along || dz == along];
                let corner = at_x && at_z;
                let edge = (at_x || at_z) && !corner;
                if corner || edge && (self.edge == 0.0 || random.next_float() > self.edge) {
                    continue;
                }
                let column = offset_by(origin, [dx, 0, dz]);
                if let Some(at) = self.ground_at(region, random, column) {
                    surface.push(at);
                }
            }
        }
        let mut places = hash_order(&surface);
        if self.pool {
            // All are looked at before the first is filled.
            places.retain(|&at| walled_in(region, at));
            places = hash_order(&places);
            for &at in &places {
                region.set_block(at, Block::WATER.default_state(), 2);
            }
        }
        for &at in &places {
            if self.chance > 0.0 && random.next_float() < self.chance {
                self.grow(region, random, at);
            }
        }
        !places.is_empty()
    }

    /// The plant of one place: on the surface, or in the water of a pool, which it then
    /// holds too.
    fn grow<R: RandomSource>(&self, region: &mut Region<'_>, random: &mut R, at: [i32; 3]) {
        // Vanilla gives the pool's plant the place under the water.
        let on = match self.pool {
            true => offset_by(at, [0, -1, 0]),
            false => at,
        };
        let above = offset_by(on, [0, -self.inwards, 0]);
        if self.vegetation.place(region, random, above) && self.pool {
            let placed: BlockState = region.block(at);
            if let Some(wet) = placed.with_property("waterlogged", "true") {
                region.set_block(at, wet, 2);
            }
        }
    }

    /// Finds the surface of one column, from the height of the origin, and lays the ground
    /// into it; gives where it starts.
    fn ground_at(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        mut pos: [i32; 3],
    ) -> Option<[i32; 3]> {
        for _ in 0..self.range {
            if !region.block(pos).air() {
                break;
            }
            pos[1] = pos[1].wrapping_add(self.inwards);
        }
        for _ in 0..self.range {
            if region.block(pos).air() {
                break;
            }
            pos[1] = pos[1].wrapping_sub(self.inwards);
        }
        let below = offset_by(pos, [0, self.inwards, 0]);
        // The face of the floor is its top, that of the ceiling its bottom.
        let face = usize::from(self.inwards < 0);
        if !region.block(pos).air() || !sturdy(region.block(below), face, FULL) {
            return None;
        }
        let mut depth = self.depth.sample(random);
        if self.deeper > 0.0 && random.next_float() < self.deeper {
            depth += 1;
        }
        let mut at = below;
        for laid in 0..depth {
            let state = self.ground.state(region, random, at);
            let there = region.block(at);
            // Where the block is already there, the next one is laid in the same place.
            if state.block().id() != there.block().id() {
                if !predicate::in_block_tag(&self.replaceable, there) {
                    return (laid != 0).then_some(below);
                }
                region.set_block(at, state, 2);
                at[1] = at[1].wrapping_add(self.inwards);
            }
        }
        Some(below)
    }
}

/// Whether the four sides and the floor of `at` would hold water.
fn walled_in(region: &Region<'_>, at: [i32; 3]) -> bool {
    // North, east, south, west and down, each with the face which looks back.
    [2, 5, 3, 4, 0].into_iter().all(|towards: usize| {
        let next = region.block(offset_by(at, STEPS[towards].1));
        sturdy(next, towards ^ 1, FULL)
    })
}

/// Positions, each once, in the order a Java `HashSet` they were added to gives them.
///
/// Not reproduced: a bucket which gets a ninth entry makes Java grow the table early, or
/// turn the bucket into a tree, which changes the order. No difference was found with
/// vanilla's own features; a data pack with large foliage or patches could differ.
pub(super) fn hash_order(set: &[[i32; 3]]) -> Vec<[i32; 3]> {
    let mut buckets = 16_usize;
    while set.len() > buckets / 4 * 3 {
        buckets *= 2;
    }
    let mut list = set.to_vec();
    // `Vec3i.hashCode`, spread as `HashMap` does. A bucket keeps the order of insertion.
    list.sort_by_key(|&[x, y, z]| {
        let hash = y.wrapping_add(z.wrapping_mul(31)).wrapping_mul(31);
        let hash = hash.wrapping_add(x) as u32;
        (hash ^ (hash >> 16)) as usize & (buckets - 1)
    });
    list
}
