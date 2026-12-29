//! `root_system` (`RootSystemFeature`): from a hollow, a tree in the first room found above,
//! rooted dirt on the way up to it and roots hanging below.

use std::sync::Arc;

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{
    Heightmap, Level, Loader, Nested, invalid, offset_by,
    predicate::{self, Predicate},
    state::StateProvider,
    survival::{FULL, Survival, sturdy},
};
use crate::{density::LoadError, random::RandomSource, region::Region};

const DOWN: usize = 0;

#[derive(Debug)]
pub struct RootSystem {
    tree: Arc<Nested>,
    /// Where the base of the tree may go.
    allowed: Predicate,
    /// The blocks which must be free above the base, and how high water may stand in them.
    room: i32,
    water_height: i32,
    /// How far off the four points are which must be level with the base, and by how much;
    /// at no distance, none are looked at.
    level: (i32, i32),
    /// How far above the hollow the tree may be.
    climb: i32,
    /// The rooted earth: how far around, the draws at each height, what it replaces.
    earth: StateProvider,
    earth_radius: i32,
    earth_attempts: i32,
    replaceable: Vec<u16>,
    /// The hanging roots, and the rule of each block their provider can give.
    hanging: StateProvider,
    hanging_radius: i32,
    hanging_span: i32,
    hanging_attempts: i32,
    hanging_rules: Vec<(u16, Survival)>,
    water: &'static [u16],
    lava: &'static [u16],
}

impl RootSystem {
    /// `None` if the hanging roots are of a block whose survival rule is not written.
    pub(super) fn from_json(json: &Value, loader: &mut Loader) -> Result<Option<Self>, LoadError> {
        let tree = loader.nested(&json["feature"])?;
        let ranged = |name: &str, least: i32, most: i32| {
            let value = json[name].as_i64().and_then(|v| i32::try_from(v).ok());
            match value.filter(|v| (least..=most).contains(v)) {
                Some(value) => Ok(value),
                None => invalid(format!("root_system: invalid {name}")),
            }
        };
        let provider = |name: &str| StateProvider::from_json(&json[name], loader);
        let block = |name: &str| Block::from_name(name).map(Block::id);
        let mut replaceable =
            predicate::holders(&json["root_replaceable"], "minecraft:block", block)?;
        replaceable.sort_unstable();
        let hanging = provider("hanging_root_state_provider")?;
        let mut blocks = Vec::new();
        hanging.blocks(&mut blocks);
        let mut hanging_rules = Vec::new();
        for block in blocks {
            let Some(rule) = Survival::of(block)? else {
                return Ok(None);
            };
            hanging_rules.push((block.id(), rule));
        }
        Ok(Some(Self {
            allowed: Predicate::from_json(&json["allowed_tree_position"], loader)?,
            room: ranged("required_vertical_space_for_tree", 1, 64)?,
            water_height: ranged("allowed_vertical_water_for_tree", 1, 64)?,
            level: (
                ranged("level_test_distance", 0, 16)?,
                ranged("max_level_deviation", 0, 64)?,
            ),
            climb: ranged("root_column_max_height", 1, 4096)?,
            earth: provider("root_state_provider")?,
            earth_radius: ranged("root_radius", 1, 64)?,
            earth_attempts: ranged("root_placement_attempts", 1, 256)?,
            replaceable,
            hanging,
            hanging_radius: ranged("hanging_root_radius", 1, 64)?,
            hanging_span: ranged("hanging_roots_vertical_span", 1, 16)?,
            hanging_attempts: ranged("hanging_root_placement_attempts", 1, 256)?,
            hanging_rules,
            water: predicate::tag("minecraft:fluid", "minecraft:water")?,
            lava: predicate::tag("minecraft:fluid", "minecraft:lava")?,
            tree,
        }))
    }

    /// The most one placement can cost: a tree tried at every height, then the earth of
    /// every height and the roots.
    pub(super) fn cost(&self) -> u64 {
        let looked = self.allowed.cost().saturating_add(self.room as u64 + 8);
        let earth = (self.earth.cost() + 1).saturating_mul(self.earth_attempts as u64);
        let height = looked
            .saturating_add(self.tree.work())
            .saturating_add(earth);
        let hanging = (self.hanging.cost() + 8).saturating_mul(self.hanging_attempts as u64);
        height
            .saturating_mul(self.climb as u64)
            .saturating_add(hanging)
    }

    /// The tree it places, and itself.
    pub(super) fn depth(&self) -> u32 {
        self.tree.depth() + 1
    }

    /// Nothing but in air; from there it counts as placed whether a tree is found or not.
    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        if !region.block(origin).air() {
            return false;
        }
        if let Some(below) = self.tree_above(region, random, origin) {
            self.root_earth(region, random, origin, below);
            self.hang_roots(region, random, origin);
        }
        true
    }

    /// Climbs from `origin` to the first height where the tree stands; gives how many blocks
    /// of earth are to be rooted below it. Climbing ends above the ground, and at a place
    /// for a tree which has no firm floor.
    fn tree_above(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        [x, y, z]: [i32; 3],
    ) -> Option<i32> {
        for climbed in 0..self.climb {
            let base = [x, y.wrapping_add(climbed + 1), z];
            if region.height(Heightmap::WorldSurface, x, z) < base[1] {
                return None;
            }
            if !self.allowed.test(region, base) || !self.has_room(region, base) {
                continue;
            }
            let floor = region.block(offset_by(base, [0, -1, 0]));
            if self.lava.contains(&floor.fluid().id()) || !floor.legacy_solid() {
                return None;
            }
            if self.tree.place(region, random, base) {
                return Some(climbed);
            }
        }
        None
    }

    fn has_room(&self, region: &Region<'_>, base: [i32; 3]) -> bool {
        let free = |up: i32| {
            let state = region.block(offset_by(base, [0, up, 0]));
            // Water may stand at the bottom, its height counted from the floor.
            state.air() || up < self.water_height && self.water.contains(&state.fluid().id())
        };
        if !(1..=self.room).all(free) {
            return false;
        }
        let (distance, deviation) = self.level;
        let sides = [[0, 1], [-1, 0], [0, -1], [1, 0]];
        distance == 0
            || sides.iter().all(|[dx, dz]| {
                let at = |up| region.block(offset_by(base, [dx * distance, up, dz * distance]));
                !at(-deviation).air() && at(deviation).air()
            })
    }

    /// At each height from `origin`, draws around the column.
    fn root_earth(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        height: i32,
    ) {
        for up in 0..height {
            for _ in 0..self.earth_attempts {
                let [dx, dz] = [0, 1].map(|_| spread(random, self.earth_radius));
                let at = offset_by(origin, [dx, up, dz]);
                let state = region.block(at);
                if predicate::in_block_tag(&self.replaceable, state) {
                    let earth = self.earth.state(region, random, at);
                    region.set_block(at, earth, 2);
                }
            }
        }
    }

    fn hang_roots(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) {
        for _ in 0..self.hanging_attempts {
            let dx = spread(random, self.hanging_radius);
            let dy = spread(random, self.hanging_span);
            let dz = spread(random, self.hanging_radius);
            let at = offset_by(origin, [dx, dy, dz]);
            if !region.block(at).air() {
                continue;
            }
            let state = self.hanging.state(region, random, at);
            let ceiling = region.block(offset_by(at, [0, 1, 0]));
            if self.holds(region, state, at) && sturdy(ceiling, DOWN, FULL) {
                region.set_block(at, state, 2);
            }
        }
    }

    /// `canSurvive`: what the provider kept from the world is of no rule of its list.
    fn holds(&self, region: &Region<'_>, state: BlockState, at: [i32; 3]) -> bool {
        let id = state.block().id();
        match self.hanging_rules.iter().find(|rule| rule.0 == id) {
            Some((_, rule)) => rule.survives(region, state, at),
            None => state.air(),
        }
    }
}

/// The difference of two draws under `bound`: near the middle more often than not.
fn spread(random: &mut impl RandomSource, bound: i32) -> i32 {
    random.next_int_bounded(bound) - random.next_int_bounded(bound)
}
