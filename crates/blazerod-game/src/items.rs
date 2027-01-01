//! What item entities do among the [`Store`]'s entities: their tick, merging, and being found.

use blazerod_worldgen::random::LegacyRandom;

use crate::body::cell;
use crate::collision::{BlockView, Bounds, Collider};
use crate::entities::{Entity, Key, Store, section};
use crate::item_entity::{HALF_WIDTH, HEIGHT, ItemEntity};
use crate::mob::Mob;

pub(crate) fn meet(a: Bounds, b: Bounds) -> bool {
    (0..3).all(|i| a.min[i] < b.max[i] && a.max[i] > b.min[i])
}

/// The blocks which hold the position of every item whose box may meet `area`.
pub(crate) fn reached_blocks(area: Bounds) -> ([i32; 3], [i32; 3]) {
    // An item meets the area from at most this far from it, give or take a rounding.
    let below = [HALF_WIDTH, HEIGHT, HALF_WIDTH].map(|by| by + 1.0e-6);
    let above = [HALF_WIDTH, 0.0, HALF_WIDTH].map(|by| by + 1.0e-6);
    let low = cell([0, 1, 2].map(|a| area.min[a] - below[a]));
    (low, cell([0, 1, 2].map(|a| area.max[a] + above[a])))
}

/// The sections which hold the position of every item whose box may meet `area`.
/// How far beyond an area the entity which meets it may stand.
const LARGEST: f64 = 8.0;

pub(crate) fn reached(area: Bounds) -> ([i32; 3], [i32; 3]) {
    // An item meets the area from at most this far from it.
    let below = [HALF_WIDTH, HEIGHT, HALF_WIDTH];
    let above = [HALF_WIDTH, 0.0, HALF_WIDTH];
    let low = section([0, 1, 2].map(|a| area.min[a] - below[a]));
    (low, section([0, 1, 2].map(|a| area.max[a] + above[a])))
}

impl Store {
    /// `ItemEntity.tick` of the item at `at`. What it merges with and takes whole goes to
    /// `gone`.
    pub(crate) fn tick_item(
        &mut self,
        at: usize,
        world: &impl BlockView,
        collider: &mut Collider,
        random: &mut LegacyRandom,
        min_y: i32,
        gone: &mut Vec<i32>,
    ) {
        let fast_lava = self.dimension == 1;
        let Some(item) = self.at_mut::<ItemEntity>(at) else {
            return;
        };
        // `fast_lava`, which only the Nether has.
        let Some((before, moved)) = item.advance(world, collider, random, min_y, fast_lava) else {
            return;
        };
        let rate = if moved { 2 } else { 40 };
        if item.ticks.is_multiple_of(rate) && item.mergeable() {
            self.merge_around(at, gone);
        }
        if let Some(item) = self.at_mut::<ItemEntity>(at) {
            item.grow_old(before);
        }
    }

    /// `mergeWithNeighbours`: those whose box meets ours, widened by half a block on each side.
    ///
    /// Vanilla lists every mergeable neighbour, then tries each. Only a stack of the same item
    /// that fits can merge, and one that does not fit now never will: a stack that absorbs only
    /// grows. The others are not listed. This does not hold above 64, where a merge can give
    /// items back.
    fn merge_around(&mut self, at: usize, gone: &mut Vec<i32>) {
        let Some(item) = self.at::<ItemEntity>(at) else {
            return;
        };
        let mut reach = item.bounds();
        for axis in [0, 2] {
            reach.min[axis] -= 0.5;
            reach.max[axis] += 0.5;
        }
        let (kind, max) = (item.stack.kind.item, item.stack.kind.max);
        let room = if max <= 64 {
            max - item.stack.count
        } else {
            i32::MAX
        };
        let mut near = std::mem::take(&mut self.scratch);
        near.clear();
        // Listed before the first merge, as vanilla does.
        let (low, high) = reached_blocks(reach);
        self.find_in_blocks(
            low,
            high,
            (Key::Item(kind), room),
            |other, found| {
                other != at
                    && matches!(found, Entity::Item(found)
                        if found.mergeable()
                            && found.stack.count <= room
                            && meet(found.bounds(), reach))
            },
            &mut near,
        );
        for &other in &near {
            let Some((item, other)) = self.two_mut::<ItemEntity>(at, other) else {
                continue;
            };
            if other.mergeable() {
                item.merge(other);
                if other.removed {
                    gone.push(other.id);
                }
                if item.removed {
                    break;
                }
            }
        }
        self.scratch = near;
    }

    /// Whether the box of any entity but those gone meets `area`.
    pub(crate) fn any_within(&self, area: Bounds) -> bool {
        // The largest are boxes a few blocks wide, filed where their feet are.
        let low = section(area.min.map(|c| c - LARGEST));
        let high = section(area.max.map(|c| c + LARGEST));
        let keep = |_, entity: &Entity| !entity.removed() && meet(entity.body().bounds(), area);
        let mut found = Vec::new();
        self.find(low, high, None, keep, &mut found);
        !found.is_empty()
    }

    /// The creatures whose box meets `area`.
    pub(crate) fn mobs_within(&self, area: Bounds, keep: impl Fn(&Mob) -> bool) -> Vec<i32> {
        let mut found = Vec::new();
        let (low, high) = reached(area);
        let keep = |_, entity: &Entity| {
            matches!(entity, Entity::Mob(mob)
                if keep(mob) && meet(mob.body.bounds(), area))
        };
        self.find(low, high, None, keep, &mut found);
        found
            .into_iter()
            .map(|at| self.entry(at).entity.id())
            .collect()
    }

    /// The items present whose box meets `area`, in the order merging walks them.
    pub(crate) fn items_within(
        &self,
        area: Bounds,
        keep: impl Fn(&ItemEntity) -> bool,
    ) -> Vec<i32> {
        let mut found = Vec::new();
        let (low, high) = reached(area);
        let keep = |_, entity: &Entity| {
            matches!(entity, Entity::Item(item)
                if !item.removed && keep(item) && meet(item.bounds(), area))
        };
        self.find(low, high, None, keep, &mut found);
        found
            .into_iter()
            .map(|at| self.entry(at).entity.id())
            .collect()
    }
}

#[cfg(test)]
mod tests;
