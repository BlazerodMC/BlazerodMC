//! `fallen_tree` (`FallenTreeFeature`): a stump, and the rest of the trunk lying near it.

use blazerod_data::BlockState;
use serde_json::Value;

use super::decorator::{Context, Decorator};
use crate::{
    density::LoadError,
    feature::{
        Level, Loader, invalid, mark_above, offset_by,
        predicate::{in_block_tag, tag},
        state::StateProvider,
        survival::{STEPS, sturdy},
    },
    provider::IntProvider,
    random::RandomSource,
    region::Region,
};

#[derive(Debug)]
pub struct FallenTree {
    trunk: StateProvider,
    length: IntProvider,
    stump_decorators: Vec<Decorator>,
    log_decorators: Vec<Decorator>,
    replaceable: &'static [u16],
}

impl FallenTree {
    /// `None` with a decorator which is not written.
    pub(in crate::feature) fn from_json(
        json: &Value,
        loader: &mut Loader,
    ) -> Result<Option<Self>, LoadError> {
        let mut decorators = |key: &str| {
            let Some(list) = json[key].as_array() else {
                return invalid(format!("fallen tree: no {key}"));
            };
            let list = list.iter().map(|d| Decorator::from_json(d, loader));
            list.collect::<Result<Option<Vec<_>>, _>>()
        };
        let length = IntProvider::from_json(&json["log_length"])
            .filter(|length| length.bounds()[0] >= 0 && length.most() <= 16);
        let Some(length) = length else {
            return invalid("fallen tree: invalid log_length");
        };
        let (Some(stump_decorators), Some(log_decorators)) = (
            decorators("stump_decorators")?,
            decorators("log_decorators")?,
        ) else {
            return Ok(None);
        };
        Ok(Some(Self {
            trunk: StateProvider::from_json(&json["trunk_provider"], loader)?,
            length,
            stump_decorators,
            log_decorators,
            replaceable: tag("minecraft:block", "minecraft:replaceable_by_trees")?,
        }))
    }

    pub(in crate::feature) fn depth(&self) -> u32 {
        let all = self.stump_decorators.iter().chain(&self.log_decorators);
        all.map(Decorator::depth).max().unwrap_or(0)
    }

    pub(in crate::feature) fn cost(&self) -> u64 {
        // The place of the log, its blocks, and what decorates them.
        let logs = self.length.most().max(0) as u64;
        let each = |decorators: &[Decorator], logs| {
            let costs = decorators.iter().map(|d| d.cost(logs, 0));
            costs.fold(0, u64::saturating_add)
        };
        let block = self.trunk.cost().saturating_add(3);
        (logs.saturating_mul(block).saturating_add(8))
            .saturating_add(each(&self.stump_decorators, 1))
            .saturating_add(each(&self.log_decorators, logs))
    }

    /// `validTreePos`.
    fn free(&self, region: &Region<'_>, pos: [i32; 3]) -> bool {
        let state = region.block(pos);
        state.air() || in_block_tag(self.replaceable, state)
    }

    /// `isOverSolidGround`.
    fn held(region: &Region<'_>, pos: [i32; 3]) -> bool {
        let (up, full) = (1, 0);
        sturdy(region.block(offset_by(pos, [0, -1, 0])), up, full)
    }

    fn set_log(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        pos: [i32; 3],
        axis: Option<&str>,
    ) {
        let mut state: BlockState = self.trunk.state(region, random, pos);
        if let Some(turned) = axis.and_then(|axis| state.with_property("axis", axis)) {
            state = turned;
        }
        region.set_block(pos, state, 3);
        mark_above(region, pos);
    }

    pub(in crate::feature) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        self.set_log(region, random, origin, None);
        let stump = [&[origin][..], &[], &[]];
        Context::run(region, random, &self.stump_decorators, stump);
        // `Direction.Plane.HORIZONTAL`: north, east, south, west.
        let side = [2, 5, 3, 4][random.next_int_bounded(4) as usize];
        let (name, step) = STEPS[side];
        let length = self.length.sample(random) - 2;
        let away = 2 + random.next_int_bounded(2);
        let mut start = offset_by(origin, step.map(|s| s * away));
        // The first place from one above down where it can lie, or six below that.
        start[1] = start[1].wrapping_add(1);
        for _ in 0..6 {
            if self.free(region, start) && Self::held(region, start) {
                break;
            }
            start[1] = start[1].wrapping_sub(1);
        }
        let log: Vec<_> = (0..length.max(0))
            .map(|i| offset_by(start, step.map(|s| s * i)))
            .collect();
        let mut gap = 0;
        for &pos in &log {
            if !self.free(region, pos) {
                return true;
            }
            gap = if Self::held(region, pos) { 0 } else { gap + 1 };
            if gap > 2 {
                return true;
            }
        }
        let axis = if matches!(name, "east" | "west") {
            "x"
        } else {
            "z"
        };
        for &pos in &log {
            self.set_log(region, random, pos, Some(axis));
        }
        Context::run(region, random, &self.log_decorators, [&log, &[], &[]]);
        true
    }
}
