//! The features of the Nether which no other dimension has: `netherrack_replace_blobs`,
//! `delta_feature`, `random_neighbor_spread` and `huge_fungus`.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{
    Level, Loader, invalid,
    predicate::{self, Predicate},
    state::StateProvider,
    survival,
};
use crate::{density::LoadError, provider::IntProvider, random::RandomSource, region::Region};

/// An `int` provider of which every value lies within `low..=high`.
fn provider(json: &Value, name: &str, low: i32, high: i32) -> Result<IntProvider, LoadError> {
    let fits = |p: &IntProvider| {
        let [min, max] = p.bounds();
        low <= min && max <= high
    };
    match IntProvider::from_json(&json[name]).filter(fits) {
        Some(provider) => Ok(provider),
        None => invalid(format!("{}: invalid {name}", json["type"])),
    }
}

/// `BlockPos.withinBoxByManhattanDistance`, ring after ring: every offset of the box which
/// is no further than `most` steps. Along `z` the positive side comes first.
fn outwards([rx, ry, rz]: [i32; 3], most: i32) -> impl Iterator<Item = [i32; 3]> {
    (0..=most.min(rx + ry + rz)).flat_map(move |steps| {
        let wide = rx.min(steps);
        (-wide..=wide).flat_map(move |x| {
            let high = ry.min(steps - x.abs());
            (-high..=high).flat_map(move |y| {
                let z = steps - x.abs() - y.abs();
                let near = (z <= rz).then_some([x, y, z]);
                let mirrored = near.filter(|_| z != 0).map(|[x, y, z]| [x, y, -z]);
                near.into_iter().chain(mirrored)
            })
        })
    })
}

fn offset([x, y, z]: [i32; 3], [dx, dy, dz]: [i32; 3]) -> [i32; 3] {
    [x.wrapping_add(dx), y.wrapping_add(dy), z.wrapping_add(dz)]
}

/// `netherrack_replace_blobs`: a blob of another rock, around the first block of the
/// target below the origin.
#[derive(Debug)]
pub struct ReplaceBlobs {
    target: Block,
    state: BlockState,
    radius: IntProvider,
    /// The height of the dimension: how far down the target is looked for.
    height: u32,
}

impl ReplaceBlobs {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        Ok(Self {
            target: predicate::block_state(&json["target"])?.block(),
            state: predicate::block_state(&json["state"])?,
            radius: provider(json, "radius", 0, 12)?,
            height: loader.height,
        })
    }

    /// The column down, then the largest box.
    pub(super) fn cost(&self) -> u64 {
        u64::from(self.height) + 25 * 25 * 25
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        [x, y, z]: [i32; 3],
    ) -> bool {
        let lowest = region.min_y() + 1;
        let mut at = y.clamp(lowest, region.max_y());
        while at > lowest && region.block([x, at, z]).block() != self.target {
            at -= 1;
        }
        if at <= lowest {
            return false;
        }
        let radius = [(); 3].map(|()| self.radius.sample(random));
        let [rx, ry, rz] = radius;
        let mut replaced = false;
        for step in outwards(radius, rx.max(ry).max(rz)) {
            let pos = offset([x, at, z], step);
            if region.block(pos).block() == self.target {
                region.set_block(pos, self.state, 3);
                replaced = true;
            }
        }
        replaced
    }
}

/// The blocks a delta leaves alone.
const KEPT: [Block; 7] = [
    Block::BEDROCK,
    Block::NETHER_BRICKS,
    Block::NETHER_BRICK_FENCE,
    Block::NETHER_BRICK_STAIRS,
    Block::NETHER_WART,
    Block::CHEST,
    Block::SPAWNER,
];

/// `delta_feature`: a pool set into flat ground, with a rim on one side.
#[derive(Debug)]
pub struct Delta {
    contents: BlockState,
    rim: BlockState,
    size: IntProvider,
    rim_size: IntProvider,
}

impl Delta {
    pub(super) fn from_json(json: &Value) -> Result<Self, LoadError> {
        Ok(Self {
            contents: predicate::block_state(&json["contents"])?,
            rim: predicate::block_state(&json["rim"])?,
            size: provider(json, "size", 0, 16)?,
            rim_size: provider(json, "rim_size", 0, 16)?,
        })
    }

    /// Two places of the largest pool, each with its six neighbours.
    pub(super) fn cost(&self) -> u64 {
        33 * 33 * 2 * 8
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let rimmed = random.next_double() < 0.9;
        let mut rim = || {
            if rimmed {
                self.rim_size.sample(random)
            } else {
                0
            }
        };
        let [rim_x, rim_z] = [rim(), rim()];
        let has_rim = rim_x != 0 && rim_z != 0;
        let radius_x = self.size.sample(random);
        let radius_z = self.size.sample(random);
        let mut placed = false;
        for step in outwards([radius_x, 0, radius_z], radius_x.max(radius_z)) {
            let pos = offset(origin, step);
            if !self.clear(region, pos) {
                continue;
            }
            if has_rim {
                placed = true;
                region.set_block(pos, self.rim, 3);
            }
            let within = offset(pos, [rim_x, 0, rim_z]);
            if self.clear(region, within) {
                placed = true;
                region.set_block(within, self.contents, 3);
            }
        }
        placed
    }

    /// Air above it and nowhere else, and neither the contents nor a block to keep.
    fn clear(&self, region: &Region<'_>, pos: [i32; 3]) -> bool {
        let block = region.block(pos).block();
        block != self.contents.block()
            && !KEPT.contains(&block)
            && survival::STEPS
                .iter()
                .enumerate()
                .all(|(face, &(_, step))| {
                    // The second of the directions is up.
                    region.block(offset(pos, step)).air() == (face == 1)
                })
    }
}

/// `random_neighbor_spread`: a cluster grown block by block, each against one other.
#[derive(Debug)]
pub struct NeighborSpread {
    block: StateProvider,
    /// Sorted.
    accepted: Vec<u16>,
    can_replace: Predicate,
    attempts: IntProvider,
    xz: IntProvider,
    y: IntProvider,
}

impl NeighborSpread {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        let block_id = |name: &str| Block::from_name(name).map(Block::id);
        let mut accepted =
            predicate::holders(&json["accepted_neighbors"], "minecraft:block", block_id)?;
        accepted.sort_unstable();
        accepted.dedup();
        Ok(Self {
            block: StateProvider::from_json(&json["block"], loader)?,
            accepted,
            can_replace: Predicate::from_json(&json["can_replace"], loader)?,
            attempts: provider(json, "attempts", 1, 3000)?,
            xz: provider(json, "xz_offset", -16, 16)?,
            y: provider(json, "y_offset", -16, 16)?,
        })
    }

    pub(super) fn cost(&self) -> u64 {
        let attempts = u64::from(self.attempts.bounds()[1].unsigned_abs());
        let one = self.can_replace.cost().saturating_add(self.block.cost());
        attempts.saturating_mul(one.saturating_add(7))
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let first = self.block.state(region, random, origin);
        region.set_block(origin, first, 2);
        for _ in 0..self.attempts.sample(random) {
            let x = self.xz.sample(random);
            let y = self.y.sample(random);
            let z = self.xz.sample(random);
            let pos = offset(origin, [x, y, z]);
            if !self.can_replace.test(region, pos) {
                continue;
            }
            let against = survival::STEPS
                .iter()
                .filter(|&&(_, step)| {
                    let next = region.block(offset(pos, step)).block().id();
                    self.accepted.binary_search(&next).is_ok()
                })
                .take(2);
            if against.count() == 1 {
                let state = self.block.state(region, random, pos);
                region.set_block(pos, state, 2);
            }
        }
        true
    }
}

/// `huge_fungus` as the land is made: a stem and its cap. The planted ones are grown by
/// bone meal, which is not here.
#[derive(Debug)]
pub struct HugeFungus {
    base: Block,
    stem: BlockState,
    hat: BlockState,
    decor: BlockState,
    replaceable: Predicate,
    /// The height of the generated land.
    height: u32,
}

impl HugeFungus {
    /// `None` for a planted one.
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Option<Self>, LoadError> {
        match json.get("planted") {
            None | Some(Value::Bool(false)) => {}
            Some(Value::Bool(true)) => return Ok(None),
            Some(_) => return invalid("huge_fungus: invalid planted"),
        }
        Ok(Some(Self {
            base: predicate::block_state(&json["valid_base_block"])?.block(),
            stem: predicate::block_state(&json["stem_state"])?,
            hat: predicate::block_state(&json["hat_state"])?,
            decor: predicate::block_state(&json["decor_state"])?,
            replaceable: Predicate::from_json(&json["replaceable_blocks"], loader)?,
            height: loader.anchors.height.unsigned_abs(),
        }))
    }

    /// The nine columns of the stem at its tallest, then the cap: nine by nine, at most
    /// nineteen high, each place with the vine below it.
    pub(super) fn cost(&self) -> u64 {
        let stem = self.replaceable.cost().saturating_add(2);
        stem.saturating_mul(9 * 26).saturating_add(81 * 19 * 14)
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        if region.block(offset(origin, [0, -1, 0])).block() != self.base {
            return false;
        }
        let mut height = random.next_int_between(4, 13);
        if random.next_int_bounded(12) == 0 {
            height *= 2;
        }
        if i64::from(origin[1]) + i64::from(height) + 1 >= i64::from(self.height) {
            return false;
        }
        let huge = random.next_float() < 0.06;
        region.set_block(origin, Block::AIR.default_state(), 260);
        self.stem(region, random, origin, height, huge);
        self.hat(region, random, origin, height, huge);
        true
    }

    fn stem(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        height: i32,
        huge: bool,
    ) {
        let reach = i32::from(huge);
        for dx in -reach..=reach {
            for dz in -reach..=reach {
                let corner = huge && dx.abs() == reach && dz.abs() == reach;
                for dy in 0..height {
                    let pos = offset(origin, [dx, dy, dz]);
                    if (region.block(pos).replaceable() || self.replaceable.test(region, pos))
                        && (!corner || random.next_float() < 0.1)
                    {
                        region.set_block(pos, self.stem, 3);
                    }
                }
            }
        }
    }

    fn hat(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        height: i32,
        huge: bool,
    ) {
        let vines = self.hat.block() == Block::NETHER_WART_BLOCK;
        let tall = (random.next_int_bounded(1 + height / 3) + 5).min(height);
        let start = height - tall;
        for dy in start..=height {
            let mut radius = if dy < height - random.next_int_bounded(3) {
                2
            } else {
                1
            };
            if tall > 8 && dy < start + 4 {
                radius = 3;
            }
            radius += i32::from(huge);
            for dx in -radius..=radius {
                for dz in -radius..=radius {
                    let pos = offset(origin, [dx, dy, dz]);
                    if !region.block(pos).replaceable() {
                        continue;
                    }
                    let edges = [dx.abs() == radius, dz.abs() == radius];
                    let inside = edges == [false, false] && dy != height;
                    if dy < start + 3 {
                        if !inside {
                            self.drop_block(region, random, pos, vines);
                        }
                        continue;
                    }
                    // The chances of decoration, of cap and of a vine below it.
                    let (decor, hat, vine) = if inside {
                        (0.1, 0.2, 0.1)
                    } else if edges == [true, true] {
                        (0.01, 0.7, 0.083)
                    } else {
                        (5.0e-4, 0.98, 0.07)
                    };
                    if random.next_float() < decor {
                        region.set_block(pos, self.decor, 3);
                    } else if random.next_float() < hat {
                        region.set_block(pos, self.hat, 3);
                        if random.next_float() < if vines { vine } else { 0.0 } {
                            vine_below(region, random, pos);
                        }
                    }
                }
            }
        }
    }

    /// The hanging rim of the cap: under the cap already, or by chance.
    fn drop_block(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        pos: [i32; 3],
        vines: bool,
    ) {
        if region.block(offset(pos, [0, -1, 0])).block() == self.hat.block() {
            region.set_block(pos, self.hat, 3);
        } else if f64::from(random.next_float()) < 0.15 {
            region.set_block(pos, self.hat, 3);
            if vines && random.next_int_bounded(11) == 0 {
                vine_below(region, random, pos);
            }
        }
    }
}

/// A weeping vine hanging under `hat`, if there is room for its first block.
fn vine_below(region: &mut Region<'_>, random: &mut impl RandomSource, hat: [i32; 3]) {
    let [x, y, z] = offset(hat, [0, -1, 0]);
    if !region.block([x, y, z]).air() {
        return;
    }
    let mut length = random.next_int_between(1, 5);
    if random.next_int_bounded(7) == 0 {
        length *= 2;
    }
    for down in 0..=length {
        let pos = [x, y.wrapping_sub(down), z];
        if !region.block(pos).air() {
            continue;
        }
        if down == length || !region.block(offset(pos, [0, -1, 0])).air() {
            let age = random.next_int_between(23, 25).to_string();
            let end = Block::WEEPING_VINES.default_state();
            let end = end.with_property("age", &age).unwrap_or(end);
            region.set_block(pos, end, 2);
            break;
        }
        region.set_block(pos, Block::WEEPING_VINES_PLANT.default_state(), 2);
    }
}

#[cfg(test)]
mod tests {
    use super::outwards;

    /// Nearest first, then `x`, then `y`, the positive `z` before the negative one.
    #[test]
    fn the_places_of_a_box_come_ring_after_ring() {
        let found: Vec<_> = outwards([1, 0, 1], 1).collect();
        let expected = [[0, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [1, 0, 0]];
        assert_eq!(found, expected);
        assert_eq!(outwards([1, 1, 1], 9).count(), 27);
        assert_eq!(outwards([2, 0, 3], 99).count(), 35);
    }
}
