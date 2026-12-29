//! `mangrove_root_placer` (`MangroveRootPlacer`): the roots under a trunk held above the
//! ground.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{Growth, int};
use crate::{
    density::LoadError,
    feature::{
        Level, Loader, invalid, offset_by,
        predicate::{holders, in_block_tag, tag},
        state::StateProvider,
    },
    provider::IntProvider,
    random::RandomSource,
};

/// `Direction.Plane.HORIZONTAL`: north, east, south, west.
const SIDES: [[i32; 3]; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];

#[derive(Debug)]
pub(super) struct Roots {
    /// How far above the origin the trunk starts.
    lift: IntProvider,
    provider: StateProvider,
    /// The chance of a block over a root, and what it is.
    above: Option<(f32, StateProvider)>,
    through: Vec<u16>,
    /// Where a root is of the second kind.
    muddy_in: Vec<u16>,
    muddy: StateProvider,
    /// How far from the foot of the trunk the roots reach, and how long one side may be.
    width: i32,
    length: i32,
    skew: f32,
    water: &'static [u16],
}

impl Roots {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        if crate::feature::kind(json)? != "mangrove_root_placer" {
            return invalid(format!("unknown root placer {}", json["type"]));
        }
        let placement = &json["mangrove_root_placement"];
        let chance = |value: &Value, what: &str| match value.as_f64() {
            Some(chance) if (0.0..=1.0).contains(&chance) => Ok(chance as f32),
            _ => invalid(format!("tree: invalid {what}")),
        };
        let blocks = |key: &str| {
            let block = |name: &str| Block::from_name(name).map(Block::id);
            let mut ids = holders(&placement[key], "minecraft:block", block)?;
            ids.sort_unstable();
            Ok::<_, LoadError>(ids)
        };
        let above = match json.get("above_root_placement") {
            None => None,
            Some(above) => Some((
                chance(
                    &above["above_root_placement_chance"],
                    "above_root_placement_chance",
                )?,
                StateProvider::from_json(&above["above_root_provider"], loader)?,
            )),
        };
        let Some(lift) = IntProvider::from_json(&json["trunk_offset_y"]) else {
            return invalid("tree: invalid trunk_offset_y");
        };
        Ok(Self {
            lift,
            provider: StateProvider::from_json(&json["root_provider"], loader)?,
            above,
            through: blocks("can_grow_through")?,
            muddy_in: blocks("muddy_roots_in")?,
            muddy: StateProvider::from_json(&placement["muddy_roots_provider"], loader)?,
            width: int(&placement["max_root_width"], 1, 12, "max_root_width")?,
            length: int(&placement["max_root_length"], 1, 64, "max_root_length")?,
            skew: chance(&placement["random_skew_chance"], "random_skew_chance")?,
            water: tag("minecraft:fluid", "minecraft:water")?,
        })
    }

    pub(super) fn trunk_foot(
        &self,
        random: &mut impl RandomSource,
        [x, y, z]: [i32; 3],
    ) -> [i32; 3] {
        [x, y.saturating_add(self.lift.sample(random)), z]
    }

    /// The most root positions, and blocks over them.
    pub(super) fn most(&self) -> u64 {
        4 * (self.length as u64 + 3) * 2
    }

    /// The most blocks it looks at, in a world of this height.
    pub(super) fn looked(&self) -> u64 {
        let column = self.lift.bounds()[1].clamp(0, 4096) as u64;
        column + self.most() * 3
    }

    pub(super) fn cost(&self) -> u64 {
        let above = self.above.as_ref().map_or(0, |above| above.1.cost());
        (self.provider.cost())
            .max(self.muddy.cost())
            .saturating_add(above)
    }

    /// Roots from `origin` up to the trunk at `foot` and down on its four sides. Nothing
    /// is placed unless there is room for them all.
    pub(super) fn place(
        &self,
        tree: &mut Growth<'_, '_, '_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        foot: [i32; 3],
    ) -> bool {
        for y in origin[1]..foot[1] {
            if !self.open(tree, [origin[0], y, origin[2]]) {
                return false;
            }
        }
        let mut found = vec![offset_by(foot, [0, -1, 0])];
        for side in SIDES {
            let start = offset_by(foot, side);
            let mut reached = Vec::new();
            if !self.grow(tree, random, start, [side, foot], 0, &mut reached) {
                return false;
            }
            found.append(&mut reached);
            found.push(start);
        }
        for pos in found {
            self.root(tree, random, pos);
        }
        true
    }

    /// The places one side reaches from `pos`; false if it goes on for too long.
    fn grow(
        &self,
        tree: &mut Growth<'_, '_, '_>,
        random: &mut impl RandomSource,
        pos: [i32; 3],
        [side, foot]: [[i32; 3]; 2],
        depth: i32,
        reached: &mut Vec<[i32; 3]>,
    ) -> bool {
        if depth == self.length || reached.len() > self.length as usize {
            return false;
        }
        // All the draws of one step come before the places it gives are tried.
        for next in self.steps(random, pos, side, foot).into_iter().flatten() {
            if self.open(tree, next) {
                reached.push(next);
                if !self.grow(tree, random, next, [side, foot], depth + 1, reached) {
                    return false;
                }
            }
        }
        true
    }

    /// Where a root at `pos` goes on: down, out to its side, or both near the width.
    fn steps(
        &self,
        random: &mut impl RandomSource,
        pos: [i32; 3],
        side: [i32; 3],
        foot: [i32; 3],
    ) -> [Option<[i32; 3]>; 2] {
        let below = offset_by(pos, [0, -1, 0]);
        let out = offset_by(pos, side);
        let far: u64 = (0..3).map(|a| u64::from(pos[a].abs_diff(foot[a]))).sum();
        let width = self.width as u64;
        if far > width {
            [Some(below), None]
        } else if far + 3 > width {
            let slant = random.next_float() < self.skew;
            [Some(below), slant.then(|| offset_by(out, [0, -1, 0]))]
        } else if random.next_float() < self.skew || !random.next_bool() {
            [Some(below), None]
        } else {
            [Some(out), None]
        }
    }

    fn open(&self, tree: &mut Growth<'_, '_, '_>, pos: [i32; 3]) -> bool {
        tree.looked += 1;
        let state = tree.region.block(pos);
        tree.tree.valid(state) || in_block_tag(&self.through, state)
    }

    fn root(&self, tree: &mut Growth<'_, '_, '_>, random: &mut impl RandomSource, pos: [i32; 3]) {
        tree.looked += 1;
        if in_block_tag(&self.muddy_in, tree.region.block(pos)) {
            let state = self.muddy.state(tree.region, random, pos);
            self.set(tree, pos, state);
            return;
        }
        if !self.open(tree, pos) {
            return;
        }
        let state = self.provider.state(tree.region, random, pos);
        self.set(tree, pos, state);
        let Some((chance, provider)) = &self.above else {
            return;
        };
        let over = offset_by(pos, [0, 1, 0]);
        if random.next_float() < *chance && tree.region.block(over).air() {
            let state = provider.state(tree.region, random, over);
            self.set(tree, over, state);
        }
    }

    /// Sets a block of the roots, waterlogged in water.
    fn set(&self, tree: &mut Growth<'_, '_, '_>, pos: [i32; 3], state: BlockState) {
        let water = self.water.contains(&tree.region.block(pos).fluid().id());
        let water = if water { "true" } else { "false" };
        let state = state.with_property("waterlogged", water).unwrap_or(state);
        tree.roots.insert(pos);
        tree.region.set_block(pos, state, 19);
    }
}
