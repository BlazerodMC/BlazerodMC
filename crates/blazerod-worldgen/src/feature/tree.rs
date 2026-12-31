//! `tree` (`TreeFeature`): a trunk, the foliage at its ends, then the distances of the
//! leaves, the decorators and the update of the blocks around. Trees with roots are not
//! written.

mod decorator;
pub(super) mod fallen;
mod foliage;
mod mangrove;
mod trunk;

use std::collections::HashSet;

use blazerod_data::{Block, BlockState, Fluid};
use serde_json::Value;

use self::{
    decorator::{Context, Decorator},
    foliage::Foliage,
    mangrove::Roots,
    trunk::Trunk,
};
use super::{
    Level, Loader, invalid, offset_by,
    predicate::{in_block_tag, tag},
    shape::{Shapes, Voxels},
    state::StateProvider,
    survival::{STEPS, property},
};
use crate::{density::LoadError, random::RandomSource, region::Region};

/// The blocks one tree may look at: the room around its trunk, the columns of the trunk
/// and the rows of the foliage, together. Vanilla has no limit and its own trees stay
/// under 20,000; a data pack may ask for a trunk as wide as it likes.
const MAX_TREE_BLOCKS: u64 = 1 << 19;
/// What a block of a tree costs in the units of the budget of a feature, which the
/// other kinds spend on a block read or set: a tree also keeps its positions, finds the
/// distances of its leaves and updates the blocks around them.
const BLOCK_WORK: u64 = 64;

#[derive(Debug)]
pub struct Tree {
    trunk_provider: StateProvider,
    trunk: Trunk,
    foliage_provider: StateProvider,
    foliage: Foliage,
    below_trunk: StateProvider,
    /// The roots which hold the trunk up.
    roots: Option<Roots>,
    size: Size,
    ignore_vines: bool,
    decorators: Vec<Decorator>,
    /// `replaceable_by_trees` and `logs`.
    replaceable: &'static [u16],
    logs: &'static [u16],
    leaves: &'static [u16],
    shapes: Shapes,
}

/// The room a tree asks for around its trunk (`FeatureSize`).
#[derive(Debug)]
struct Size {
    /// Below this height, `radii[0]`.
    limit: i32,
    /// From this much below the top, `radii[2]`; only for three layers.
    upper_limit: Option<i32>,
    radii: [i32; 3],
    min_clipped_height: Option<i32>,
}

impl Size {
    fn from_json(json: &Value) -> Result<Self, LoadError> {
        let number = |key: &str, default: i32, most: i32| match json.get(key) {
            None => Ok(default),
            Some(value) => int(value, 0, most, key),
        };
        let three = match super::kind(json)? {
            "two_layers_feature_size" => false,
            "three_layers_feature_size" => true,
            other => return invalid(format!("unknown feature size {other}")),
        };
        let radii = [
            number("lower_size", 0, 16)?,
            number("middle_size", 1, 16)?,
            number("upper_size", 1, 16)?,
        ];
        Ok(Self {
            limit: number("limit", 1, 81)?,
            upper_limit: three.then(|| number("upper_limit", 1, 80)).transpose()?,
            radii,
            min_clipped_height: json
                .get("min_clipped_height")
                .map(|value| int(value, 0, 80, "min_clipped_height"))
                .transpose()?,
        })
    }

    fn radius(&self, tree_height: i32, y: i32) -> i32 {
        match self.upper_limit {
            _ if y < self.limit => self.radii[0],
            Some(upper) if y < tree_height - upper => self.radii[1],
            _ => self.radii[2],
        }
    }

    fn widest(&self) -> u64 {
        self.radii.iter().fold(0, |most, &r| most.max(r)) as u64
    }
}

/// An integer of a file, within the range of vanilla's codec.
fn int(value: &Value, least: i32, most: i32, what: &str) -> Result<i32, LoadError> {
    let number = value.as_i64().and_then(|v| i32::try_from(v).ok());
    match number.filter(|v| (least..=most).contains(v)) {
        Some(number) => Ok(number),
        None => invalid(format!("tree: invalid {what} {value}")),
    }
}

impl Tree {
    pub(super) fn base_height(&self) -> i32 {
        self.trunk.base_height()
    }

    /// `None` for a tree with a part which is not written.
    pub(super) fn from_json(json: &Value, loader: &mut Loader) -> Result<Option<Self>, LoadError> {
        let Some(decorators) = json["decorators"].as_array() else {
            return invalid("tree: no decorators");
        };
        let trunk = Trunk::from_json(&json["trunk_placer"])?;
        let foliage = Foliage::from_json(&json["foliage_placer"])?;
        let (Some(trunk), Some(foliage)) = (trunk, foliage) else {
            return Ok(None);
        };
        let decorators = decorators.iter().map(|d| Decorator::from_json(d, loader));
        let decorators = decorators.collect::<Result<Option<Vec<_>>, _>>()?;
        let Some(decorators) = decorators else {
            return Ok(None);
        };
        let provider = |key: &str| StateProvider::from_json(&json[key], loader);
        let tree = Self {
            trunk_provider: provider("trunk_provider")?,
            trunk,
            foliage_provider: provider("foliage_provider")?,
            foliage,
            below_trunk: provider("below_trunk_provider")?,
            roots: (json.get("root_placer"))
                .map(|roots| Roots::from_json(roots, loader))
                .transpose()?,
            size: Size::from_json(&json["minimum_size"])?,
            ignore_vines: json["ignore_vines"].as_bool().unwrap_or(false),
            decorators,
            replaceable: tag("minecraft:block", "minecraft:replaceable_by_trees")?,
            logs: tag("minecraft:block", "minecraft:logs")?,
            leaves: tag("minecraft:block", "minecraft:leaves")?,
            shapes: Shapes::load()?,
        };
        if tree.blocks() > MAX_TREE_BLOCKS {
            return invalid("tree: too large, it may take too long");
        }
        Ok(Some(tree))
    }

    /// The most blocks the check of the room, the trunk and the foliage look at.
    fn blocks(&self) -> u64 {
        let room = self.room();
        let (trunk, leaves) = self.built();
        let roots = self.roots.as_ref().map_or(0, Roots::looked);
        room.saturating_add(trunk)
            .saturating_add(leaves)
            .saturating_add(roots)
    }

    fn room(&self) -> u64 {
        let height = self.trunk.tallest() as u64;
        (height + 2) * (2 * self.size.widest() + 1).pow(2)
    }

    /// Of the trunk and of the foliage.
    fn built(&self) -> (u64, u64) {
        let leaves = self.foliage.most(self.trunk.tallest());
        let leaves = (self.trunk.most_ends() as u64).saturating_mul(leaves);
        (self.trunk.cost(), leaves)
    }

    /// The deepest of what its decorators place.
    pub(super) fn depth(&self) -> u32 {
        self.decorators
            .iter()
            .map(Decorator::depth)
            .max()
            .unwrap_or(0)
    }

    /// The room checked, the logs, the leaves, then twice as much for the update around.
    pub(super) fn cost(&self) -> u64 {
        let (trunk, leaves) = self.built();
        let provided = (self.trunk_provider.cost()).max(self.foliage_provider.cost());
        let (roots, rooted) = (self.roots.as_ref()).map_or((0, 0), |r| (r.most(), r.cost()));
        let decorated = self.decorators.iter().fold(0_u64, |sum, decorator| {
            sum.saturating_add(decorator.cost(trunk.saturating_add(roots), leaves))
        });
        let built = trunk
            .saturating_add(leaves)
            .saturating_mul(provided.saturating_add(2));
        // The bound of the decorators is far above what they do: it is not weighed.
        let built = built.saturating_add(roots.saturating_mul(rooted.saturating_add(2)));
        let work = self.room().saturating_add(built).saturating_mul(BLOCK_WORK);
        work.saturating_add(decorated)
    }

    /// `validTreePos`.
    fn valid(&self, state: BlockState) -> bool {
        state.air() || in_block_tag(self.replaceable, state)
    }

    /// Where a log may go: a trunk may also pass through blocks of its own.
    fn takes_log(&self, state: BlockState) -> bool {
        self.valid(state) || self.trunk.passes(state)
    }

    /// `getMaxFreeTreeHeight`: the height the room around the trunk allows.
    fn free_height(
        &self,
        region: &Region<'_>,
        height: i32,
        origin: [i32; 3],
        looked: &mut u64,
    ) -> i32 {
        for y in 0..=height + 1 {
            let r = self.size.radius(height, y);
            for x in -r..=r {
                for z in -r..=r {
                    *looked += 1;
                    let state = region.block(offset_by(origin, [x, y, z]));
                    let free = self.takes_log(state) || in_block_tag(self.logs, state);
                    if !free || !self.ignore_vines && state.block() == Block::VINE {
                        return y - 2;
                    }
                }
            }
        }
        height
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let mut growth = Growth {
            tree: self,
            region,
            roots: Positions::default(),
            logs: Positions::default(),
            leaves: Positions::default(),
            looked: 0,
        };
        let grown = growth.grow(random, origin);
        // What the limit of `from_json` counts on.
        debug_assert!(growth.looked <= self.blocks());
        growth.region.count_visits(growth.looked);
        if !grown || growth.logs.0.is_empty() && growth.leaves.0.is_empty() {
            return false;
        }
        let decorations = growth.decorate(random);
        growth.update(&decorations)
    }
}

/// The positions of a part of a tree, each once, in the order they were first set.
#[derive(Default)]
struct Positions(Vec<[i32; 3]>, HashSet<[i32; 3]>);

impl Positions {
    fn insert(&mut self, pos: [i32; 3]) {
        if self.1.insert(pos) {
            self.0.push(pos);
        }
    }
}

/// A tree being built.
struct Growth<'t, 'r, 'a> {
    tree: &'t Tree,
    region: &'r mut Region<'a>,
    roots: Positions,
    /// What the trunk placer set, with what is under the trunk.
    logs: Positions,
    leaves: Positions,
    /// The blocks looked at while building.
    looked: u64,
}

impl Growth<'_, '_, '_> {
    /// `doPlace`.
    fn grow(&mut self, random: &mut impl RandomSource, origin: [i32; 3]) -> bool {
        let tree = self.tree;
        let height = tree.trunk.height(random);
        let foliage_height = tree.foliage.height(random, height);
        let radius = tree.foliage.radius(random, height - foliage_height);
        let foot = match &tree.roots {
            Some(roots) => roots.trunk_foot(random, origin),
            None => origin,
        };
        let lowest = origin[1].min(foot[1]);
        let top = origin[1].max(foot[1]).saturating_add(height + 1);
        if lowest < self.region.min_y() + 1 || top > self.region.max_y() + 1 {
            return false;
        }
        let free = tree.free_height(self.region, height, foot, &mut self.looked);
        if free < height && tree.size.min_clipped_height.is_none_or(|min| free < min) {
            return false;
        }
        if let Some(roots) = &tree.roots
            && !roots.place(self, random, origin, foot)
        {
            return false;
        }
        for end in tree.trunk.place(self, random, free, foot) {
            (tree.foliage).create(self, random, end, foliage_height, radius);
        }
        true
    }

    fn set_log(&mut self, pos: [i32; 3], state: BlockState) {
        self.logs.insert(pos);
        self.region.set_block(pos, state, 19);
    }

    /// `placeBelowTrunkBlock`.
    fn place_below(&mut self, random: &mut impl RandomSource, pos: [i32; 3]) {
        self.looked += 1;
        let below = &self.tree.below_trunk;
        if let Some(state) = below.optional(self.region, random, pos) {
            self.set_log(pos, state);
        }
    }

    /// `placeLog`, along `axis` for a branch.
    fn place_log(
        &mut self,
        random: &mut impl RandomSource,
        pos: [i32; 3],
        axis: Option<&str>,
    ) -> bool {
        self.looked += 1;
        if !self.tree.takes_log(self.region.block(pos)) {
            return false;
        }
        let mut state = self.tree.trunk_provider.state(self.region, random, pos);
        if let Some(turned) = axis.and_then(|axis| state.with_property("axis", axis)) {
            state = turned;
        }
        self.set_log(pos, state);
        true
    }

    /// `isFree`: what a trunk may grow through.
    fn is_free(&mut self, pos: [i32; 3]) -> bool {
        self.looked += 1;
        let state = self.region.block(pos);
        self.tree.takes_log(state) || in_block_tag(self.tree.logs, state)
    }

    fn is_air_or_leaves(&mut self, pos: [i32; 3]) -> bool {
        self.looked += 1;
        let state = self.region.block(pos);
        state.air() || in_block_tag(self.tree.leaves, state)
    }

    /// Whether the foliage has set a leaf there.
    fn has_leaf(&self, pos: [i32; 3]) -> bool {
        self.leaves.1.contains(&pos)
    }

    /// `tryPlaceLeaf`: whether it has set one.
    fn place_leaf(&mut self, random: &mut impl RandomSource, pos: [i32; 3]) -> bool {
        self.looked += 1;
        let there = self.region.block(pos);
        if property(there, "persistent") == "true" || !self.tree.valid(there) {
            return false;
        }
        let provider = &self.tree.foliage_provider;
        let mut state = provider.state(self.region, random, pos);
        let water = there.fluid() == Fluid::WATER && there.fluid_amount() == 8;
        let water = if water && !there.fluid_falling() {
            "true"
        } else {
            "false"
        };
        if let Some(wet) = state.with_property("waterlogged", water) {
            state = wet;
        }
        self.leaves.insert(pos);
        self.region.set_block(pos, state, 19);
        true
    }

    /// `tryPlaceLog` of a poplar: a log where the leaf of the tree's own kind is, kept
    /// with the leaves.
    fn leaf_to_log(&mut self, random: &mut impl RandomSource, pos: [i32; 3], axis: &str) {
        self.looked += 1;
        let tree = self.tree;
        let leaf = tree.foliage_provider.state(self.region, random, pos);
        if self.region.block(pos) != leaf {
            return;
        }
        let mut state = tree.trunk_provider.state(self.region, random, pos);
        if let Some(turned) = state.with_property("axis", axis) {
            state = turned;
        }
        self.leaves.insert(pos);
        self.region.set_block(pos, state, 19);
    }

    /// Runs the decorators, and gives what they set.
    fn decorate(&mut self, random: &mut impl RandomSource) -> HashSet<[i32; 3]> {
        let parts = [&self.logs.0[..], &self.leaves.0[..], &self.roots.0[..]];
        Context::run(self.region, random, &self.tree.decorators, parts)
    }

    /// The distances of the leaves to the logs, then the update around all that was set.
    fn update(&mut self, decorations: &HashSet<[i32; 3]>) -> bool {
        let built = self
            .logs
            .0
            .iter()
            .chain(&self.leaves.0)
            .chain(&self.roots.0);
        let all = built.chain(decorations).copied();
        let Some(mut voxels) = Voxels::around(all) else {
            return false;
        };
        let mut waiting = self.logs.0.clone();
        for &pos in waiting.iter().chain(decorations).chain(&self.roots.0) {
            voxels.fill(pos);
        }
        let shapes = &self.tree.shapes;
        let mut next = Vec::new();
        let mut distance = 1;
        while !waiting.is_empty() {
            for pos in waiting.drain(..) {
                for (_, step) in STEPS {
                    let neighbour = offset_by(pos, step);
                    if !voxels.free(neighbour) {
                        continue;
                    }
                    let state = self.region.block(neighbour);
                    if shapes.leaf_distance(state).is_none_or(|d| d < distance) {
                        continue;
                    }
                    if let Some(near) = state.with_property("distance", &distance.to_string()) {
                        self.region.set_block(neighbour, near, 19);
                    }
                    voxels.fill(neighbour);
                    if distance + 1 < 7 {
                        next.push(neighbour);
                    }
                }
            }
            std::mem::swap(&mut waiting, &mut next);
            distance += 1;
        }
        for &leaf in &self.leaves.0 {
            voxels.fill(leaf);
        }
        let connect = self.region.connect();
        shapes.at_edge(self.region, &voxels, &connect);
        true
    }
}
