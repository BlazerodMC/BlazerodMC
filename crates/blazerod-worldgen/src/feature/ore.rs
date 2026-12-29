//! `ore` and `scattered_ore` (`OreFeature`, `ScatteredOreFeature`), with the rule tests
//! which say what they replace.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{
    Level,
    predicate::{block_state, tag},
    qualified,
};
use crate::{density::LoadError, mth, random::RandomSource, region::Region};

/// Vanilla has no limit on the rule tests of an ore; its own have about ten.
const MAX_RULES: usize = 256;

fn invalid<T>(why: impl Into<String>) -> Result<T, LoadError> {
    Err(LoadError(why.into()))
}

#[derive(Debug)]
enum Rule {
    Always,
    Block(u16),
    State(BlockState),
    Tag(&'static [u16]),
    Height([i32; 2]),
    RandomBlock(u16, f32),
    RandomState(BlockState, f32),
    All(Vec<Rule>),
    Any(Vec<Rule>),
    Not(Box<Rule>),
}

impl Rule {
    /// `count` is what the rules may still hold.
    fn from_json(json: &Value, count: &mut usize) -> Result<Self, LoadError> {
        *count = match count.checked_sub(1) {
            Some(count) => count,
            None => return invalid("too many rule tests"),
        };
        let kind = json["predicate_type"].as_str().map(qualified);
        let block = || {
            let block = json["block"].as_str().map(qualified);
            let block = block.as_deref().and_then(Block::from_name);
            block.map_or_else(
                || invalid(format!("unknown block {}", json["block"])),
                |block| Ok(block.id()),
            )
        };
        let probability = || {
            let value = json["probability"].as_f64();
            value.map_or_else(|| invalid("no probability"), |v| Ok(v as f32))
        };
        let list = |count: &mut usize| {
            let Some(rules) = json["rules"].as_array() else {
                return invalid("no rules");
            };
            let rule = |json| Self::from_json(json, count);
            rules.iter().map(rule).collect::<Result<Vec<_>, _>>()
        };
        Ok(match kind.as_deref() {
            Some("minecraft:always_true") => Self::Always,
            Some("minecraft:block_match") => Self::Block(block()?),
            Some("minecraft:blockstate_match") => Self::State(block_state(&json["block_state"])?),
            Some("minecraft:tag_match") => {
                let name = json["tag"].as_str().unwrap_or_default();
                Self::Tag(tag("minecraft:block", name)?)
            }
            Some("minecraft:height_match") => {
                let end = |key| json[key].as_i64().and_then(|v| i32::try_from(v).ok());
                let (Some(min), Some(max)) = (end("min_inclusive"), end("max_inclusive")) else {
                    return invalid("height_match: no bounds");
                };
                Self::Height([min, max])
            }
            Some("minecraft:random_block_match") => Self::RandomBlock(block()?, probability()?),
            Some("minecraft:random_blockstate_match") => {
                Self::RandomState(block_state(&json["block_state"])?, probability()?)
            }
            Some("minecraft:all_of") => Self::All(list(count)?),
            Some("minecraft:any_of") => Self::Any(list(count)?),
            Some("minecraft:not") => Self::Not(Box::new(Self::from_json(&json["rule"], count)?)),
            _ => return invalid(format!("unknown rule test {}", json["predicate_type"])),
        })
    }

    /// The random ones draw only for the block they look for.
    fn test(&self, state: BlockState, y: i32, random: &mut impl RandomSource) -> bool {
        match self {
            Self::Always => true,
            Self::Block(block) => state.block().id() == *block,
            Self::State(wanted) => state == *wanted,
            Self::Tag(blocks) => blocks.contains(&state.block().id()),
            Self::Height([min, max]) => (*min..=*max).contains(&y),
            Self::RandomBlock(block, chance) => {
                state.block().id() == *block && random.next_float() < *chance
            }
            Self::RandomState(wanted, chance) => state == *wanted && random.next_float() < *chance,
            Self::All(rules) => rules.iter().all(|rule| rule.test(state, y, random)),
            Self::Any(rules) => rules.iter().any(|rule| rule.test(state, y, random)),
            Self::Not(rule) => !rule.test(state, y, random),
        }
    }
}

/// The configuration of both kinds.
#[derive(Debug)]
pub struct Ore {
    /// What is replaced, and by what: the first rule which holds wins.
    targets: Vec<(Rule, BlockState)>,
    size: i32,
    /// The chance that a block next to air is left as it is.
    discard: f32,
    rules: u64,
}

impl Ore {
    pub(super) fn from_json(json: &Value) -> Result<Self, LoadError> {
        let size = json["size"].as_i64().filter(|size| (0..=64).contains(size));
        let discard = json["discard_chance_on_air_exposure"].as_f64();
        let discard = discard.filter(|chance| (0.0..=1.0).contains(chance));
        let targets = json["targets"].as_array();
        let (Some(size), Some(discard), Some(targets)) = (size, discard, targets) else {
            return invalid("ore: invalid size, discard chance or targets");
        };
        let mut left = MAX_RULES;
        let targets = targets
            .iter()
            .map(|target| {
                let rule = Rule::from_json(&target["target"], &mut left)?;
                Ok((rule, block_state(&target["state"])?))
            })
            .collect::<Result<_, LoadError>>()?;
        Ok(Self {
            targets,
            size: size as i32,
            discard: discard as f32,
            rules: (MAX_RULES - left) as u64,
        })
    }

    /// The most blocks one placement can look at, each against every rule.
    pub(super) fn cost(&self) -> u64 {
        let size = self.size as u64;
        let radius = size.div_ceil(16) + 1;
        let across = 2 * (size.div_ceil(8) + radius);
        size * size + across * across * (2 * radius + 3) * (self.rules + 6)
    }

    /// Whether the block may be replaced, given what is around it.
    fn exposed_enough(
        &self,
        region: &Region<'_>,
        random: &mut impl RandomSource,
        [x, y, z]: [i32; 3],
    ) -> bool {
        if self.discard <= 0.0 || self.discard < 1.0 && random.next_float() >= self.discard {
            return true;
        }
        let around = [
            [x, y.wrapping_sub(1), z],
            [x, y.wrapping_add(1), z],
            [x, y, z.wrapping_sub(1)],
            [x, y, z.wrapping_add(1)],
            [x.wrapping_sub(1), y, z],
            [x.wrapping_add(1), y, z],
        ];
        !around.into_iter().any(|pos| region.block(pos).air())
    }

    /// What replaces the block at `pos`, if anything does.
    fn replacement(
        &self,
        region: &Region<'_>,
        random: &mut impl RandomSource,
        pos: [i32; 3],
    ) -> Option<BlockState> {
        let state = region.block(pos);
        let target = self
            .targets
            .iter()
            .find(|(rule, _)| rule.test(state, pos[1], random));
        let (_, ore) = target?;
        self.exposed_enough(region, random, pos).then_some(*ore)
    }

    /// `scattered_ore`: single blocks, further from the origin as their number grows.
    pub(super) fn scatter(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        for i in 0..random.next_int_bounded(self.size + 1) {
            let reach = i.min(7) as f32;
            let pos = origin.map(|start| {
                let offset = (random.next_float() - random.next_float()) * reach;
                // `Math.round`: halves go up.
                start.wrapping_add((f64::from(offset) + 0.5).floor() as i32)
            });
            if let Some(ore) = self.replacement(region, random, pos) {
                region.set_block(pos, ore, 2);
            }
        }
        true
    }

    /// `ore`: a vein of spheres along a segment.
    pub(super) fn vein(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let [ox, oy, oz] = origin;
        let size = self.size;
        let dir = f64::from(random.next_float() * std::f32::consts::PI);
        let spread = size as f32 / 8.0;
        let radius = ((size as f32 / 16.0 * 2.0 + 1.0) / 2.0).ceil() as i32;
        let [dx, dz] = [pxfm::f_sin(dir), pxfm::f_cos(dir)].map(|v| v * f64::from(spread));
        // Heights wrap as Java's do: a datapack may put a vein anywhere.
        let mut y = || f64::from(oy.wrapping_add(random.next_int_bounded(3)).wrapping_sub(2));
        let start = [f64::from(ox) + dx, y(), f64::from(oz) + dz];
        let end = [f64::from(ox) - dx, y(), f64::from(oz) - dz];
        let reach = spread.ceil() as i32 + radius;
        let corner = [
            ox.wrapping_sub(reach),
            oy.wrapping_sub(2).wrapping_sub(radius),
            oz.wrapping_sub(reach),
        ];
        let across = 2 * reach;
        // Nothing to do in a vein wholly above the ground.
        let mut columns = (0..across).flat_map(|x| (0..across).map(move |z| [x, z]));
        let ground = |[x, z]: [i32; 2]| {
            let [x, z] = [corner[0].wrapping_add(x), corner[2].wrapping_add(z)];
            region.height(super::Heightmap::OceanFloorWg, x, z) >= corner[1]
        };
        if !columns.any(ground) {
            return false;
        }

        let mut spheres = self.spheres(random, start, end);
        drop_covered(&mut spheres, start, end);
        let mut spans = vec![[i32::MAX, i32::MIN]; (across * across) as usize];
        for &[x, y, z, r] in &spheres {
            if r < 0.0 {
                continue;
            }
            let squared = r * r;
            let range = |centre: f64, corner: i32| {
                let low = ((centre - r).floor() as i32).max(corner);
                low..=((centre + r).floor() as i32)
                    .max(low)
                    .min(corner.wrapping_add(across - 1))
            };
            for bx in range(x, corner[0]) {
                let dx = f64::from(bx) + 0.5 - x;
                let after_x = squared - dx * dx;
                if after_x <= 0.0 {
                    continue;
                }
                for bz in range(z, corner[2]) {
                    let dz = f64::from(bz) + 0.5 - z;
                    let left = after_x - dz * dz;
                    if left <= 0.0 {
                        continue;
                    }
                    let half = left.sqrt();
                    let low = ((y - 0.5 - half).floor() as i32)
                        .wrapping_add(1)
                        .max(region.min_y());
                    let high = ((y - 0.5 + half).ceil() as i32)
                        .wrapping_sub(1)
                        .min(region.max_y());
                    if low <= high {
                        let column =
                            bx.wrapping_sub(corner[0]) * across + bz.wrapping_sub(corner[2]);
                        let span = &mut spans[column as usize];
                        *span = [span[0].min(low), span[1].max(high)];
                    }
                }
            }
        }

        let mut placed = false;
        for (column, [low, high]) in spans.into_iter().enumerate() {
            let column = column as i32;
            let x = corner[0].wrapping_add(column / across);
            let z = corner[2].wrapping_add(column % across);
            if !region.can_write([x, 0, z]) {
                continue;
            }
            for y in low..=high {
                if let Some(ore) = self.replacement(region, random, [x, y, z]) {
                    region.set_section_block([x, y, z], ore);
                    placed = true;
                }
            }
        }
        placed
    }

    /// The centre and radius of each sphere of a vein.
    fn spheres(
        &self,
        random: &mut impl RandomSource,
        start: [f64; 3],
        end: [f64; 3],
    ) -> Vec<[f64; 4]> {
        let sphere = |i| {
            let step = i as f32 / self.size as f32;
            let at = |a: usize| start[a] + f64::from(step) * (end[a] - start[a]);
            let [x, y, z] = [at(0), at(1), at(2)];
            let width = random.next_double() * f64::from(self.size) / 16.0;
            let swell = mth::sin(std::f32::consts::PI * step) + 1.0;
            [x, y, z, (f64::from(swell) * width + 1.0) / 2.0]
        };
        (0..self.size).map(sphere).collect()
    }
}

/// Marks with a negative radius each sphere of a vein which a wider one covers.
fn drop_covered(spheres: &mut [[f64; 4]], start: [f64; 3], end: [f64; 3]) {
    let widest = spheres.iter().map(|sphere| sphere[3]).fold(0.0, f64::max);
    let length = (0..3)
        .map(|a| (end[a] - start[a]).powi(2))
        .sum::<f64>()
        .sqrt();
    // The spheres lie in their order along the segment, so far from each other.
    let apart = length / spheres.len() as f64;
    for first in 0..spheres.len() {
        // Further off than the widest radius, no two radii differ by the distance.
        let in_reach = (first + 1..spheres.len())
            .map(|second| (second, (second - first) as f64 * apart))
            .take_while(|&(_, distance)| distance <= widest);
        for (second, distance) in in_reach {
            let standing = |sphere: usize| spheres[sphere][3] > 0.0;
            if standing(first)
                && standing(second)
                && let Some(lost) = covered(spheres, [first, second], distance)
            {
                spheres[lost][3] = -1.0;
            }
        }
    }
}

/// Which of two spheres `distance` apart the other covers, if their radii differ by more
/// than that: the narrower one.
fn covered(spheres: &[[f64; 4]], [first, second]: [usize; 2], distance: f64) -> Option<usize> {
    let wider_by = spheres[first][3] - spheres[second][3];
    let lost = if wider_by > 0.0 { second } else { first };
    (wider_by * wider_by > distance * distance).then_some(lost)
}

#[cfg(test)]
mod tests {
    use super::drop_covered;

    /// The marks left on many small veins. The blocks of a vein hardly tell them, as a
    /// covered sphere adds none: the digest is that of the marks before the rewrite.
    #[test]
    fn covered_spheres_are_marked() {
        let mut x = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move |bound: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % bound
        };
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for _ in 0..20_000 {
            let count = next(20) as usize;
            // Of no length one time in eight: spheres no distance apart.
            let end = if next(8) == 0 {
                [0.0; 3]
            } else {
                [next(9) as f64, next(5) as f64, next(9) as f64]
            };
            // Whole radii meet whole distances exactly.
            let whole = next(2) == 0;
            let mut spheres: Vec<[f64; 4]> = (0..count)
                .map(|_| {
                    let radius = if whole {
                        next(9) as f64
                    } else {
                        next(1 << 40) as f64 / (1_u64 << 37) as f64
                    };
                    [0.0, 0.0, 0.0, radius - 1.0]
                })
                .collect();
            drop_covered(&mut spheres, [0.0; 3], end);
            for sphere in &spheres {
                hash = (hash ^ sphere[3].to_bits()).wrapping_mul(0x100_0000_01b3);
            }
        }
        assert_eq!(hash, 0x8978_5ee7_a49a_34df, "{hash:#x}");
    }
}
