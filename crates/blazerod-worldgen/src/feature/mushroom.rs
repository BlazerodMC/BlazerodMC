//! `huge_brown_mushroom` and `huge_red_mushroom`: a stem under a flat or a domed cap
//! (`AbstractHugeMushroomFeature`).

use blazerod_data::BlockState;
use serde_json::Value;

use super::{
    Level, Loader, invalid, offset_by,
    predicate::{Predicate, in_block_tag, tag},
    state::StateProvider,
};
use crate::{density::LoadError, random::RandomSource, region::Region};

/// Vanilla bounds no radius; its own are 2 and 3, and a chunk writes no further than 16.
const WIDEST: i64 = 16;
/// The tallest stem: 6, doubled.
const TALLEST: u64 = 12;

#[derive(Debug)]
pub struct Mushroom {
    red: bool,
    radius: i32,
    cap: StateProvider,
    stem: StateProvider,
    on: Predicate,
    leaves: &'static [u16],
    replaceable: &'static [u16],
}

impl Mushroom {
    pub(super) fn from_json(json: &Value, loader: &Loader, red: bool) -> Result<Self, LoadError> {
        let radius = match json.get("foliage_radius") {
            Some(radius) => radius.as_i64().filter(|r| (0..=WIDEST).contains(r)),
            None => Some(2),
        };
        let Some(radius) = radius else {
            return invalid("huge mushroom: invalid foliage_radius".to_owned());
        };
        Ok(Self {
            red,
            radius: radius as i32,
            cap: StateProvider::from_json(&json["cap_provider"], loader)?,
            stem: StateProvider::from_json(&json["stem_provider"], loader)?,
            on: Predicate::from_json(&json["can_place_on"], loader)?,
            leaves: tag("minecraft:block", "leaves")?,
            replaceable: tag("minecraft:block", "replaceable_by_mushrooms")?,
        })
    }

    pub(super) fn cost(&self) -> u64 {
        let across = 2 * self.radius as u64 + 1;
        let level = across * across;
        // Every level looked through, four of them capped, then the stem.
        let room = level * (TALLEST + 1);
        let cap = (4 * level).saturating_mul(self.cap.cost().saturating_add(1));
        let stem = TALLEST.saturating_mul(self.stem.cost().saturating_add(1));
        self.on
            .cost()
            .saturating_add(room)
            .saturating_add(cap)
            .saturating_add(stem)
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let mut height = random.next_int_bounded(3) + 4;
        if random.next_int_bounded(12) == 0 {
            height *= 2;
        }
        if !self.fits(region, origin, height) {
            return false;
        }
        if self.red {
            self.dome(region, random, origin, height);
        } else {
            self.plate(region, random, origin, height);
        }
        for dy in 0..height {
            let state = self.stem.state(region, random, origin);
            self.put(region, offset_by(origin, [0, dy, 0]), state);
        }
        true
    }

    /// Whether it stands in the world, on what it may, with only air and leaves around.
    /// A red one asks for its column alone: vanilla measures its cap without a height.
    fn fits(&self, region: &Region<'_>, origin: [i32; 3], height: i32) -> bool {
        let y = origin[1];
        if y <= region.min_y() || y.saturating_add(height) >= region.max_y() {
            return false;
        }
        if !self.on.test(region, offset_by(origin, [0, -1, 0])) {
            return false;
        }
        (0..=height).all(|dy| {
            let radius = if self.red || dy <= 3 { 0 } else { self.radius };
            (-radius..=radius).all(|dx| {
                (-radius..=radius).all(|dz| {
                    let state = region.block(offset_by(origin, [dx, dy, dz]));
                    state.air() || in_block_tag(self.leaves, state)
                })
            })
        })
    }

    /// The flat cap of a brown one: a square without its corners, at the height of the
    /// stem's end. Its sides show on the rim.
    fn plate(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        height: i32,
    ) {
        let r = self.radius;
        for dx in -r..=r {
            for dz in -r..=r {
                let [x_edge, z_edge] = [dx, dz].map(|d| d == -r || d == r);
                if x_edge && z_edge {
                    continue;
                }
                let faces = [
                    ("west", dx == -r || z_edge && dx == 1 - r),
                    ("east", dx == r || z_edge && dx == r - 1),
                    ("north", dz == -r || x_edge && dz == 1 - r),
                    ("south", dz == r || x_edge && dz == r - 1),
                ];
                let state = shown(self.cap.state(region, random, origin), &faces);
                self.put(region, offset_by(origin, [dx, height, dz]), state);
            }
        }
    }

    /// The cap of a red one: the sides of a square over three levels, then its top, one
    /// narrower.
    fn dome(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        height: i32,
    ) {
        let inner = self.radius - 2;
        for dy in height - 3..=height {
            let r = if dy < height {
                self.radius
            } else {
                self.radius - 1
            };
            for dx in -r..=r {
                for dz in -r..=r {
                    let [x_edge, z_edge] = [dx, dz].map(|d| d == -r || d == r);
                    if dy < height && x_edge == z_edge {
                        continue;
                    }
                    let faces = [
                        ("up", dy >= height - 1),
                        ("west", dx < -inner),
                        ("east", dx > inner),
                        ("north", dz < -inner),
                        ("south", dz > inner),
                    ];
                    let state = shown(self.cap.state(region, random, origin), &faces);
                    self.put(region, offset_by(origin, [dx, dy, dz]), state);
                }
            }
        }
    }

    /// Where there is air or what a mushroom may grow through.
    fn put(&self, region: &mut Region<'_>, at: [i32; 3], state: BlockState) {
        let there = region.block(at);
        if there.air() || in_block_tag(self.replaceable, there) {
            region.set_block(at, state, 3);
        }
    }
}

/// `trySetValue` of each face: a block without the property keeps its state.
fn shown(mut state: BlockState, faces: &[(&str, bool)]) -> BlockState {
    for &(face, shows) in faces {
        let value = if shows { "true" } else { "false" };
        state = state.with_property(face, value).unwrap_or(state);
    }
    state
}

#[cfg(test)]
mod tests;
