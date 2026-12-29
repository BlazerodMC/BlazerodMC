//! The foliage placers (`FoliagePlacer` and its subclasses): rows of leaves around the
//! ends of a trunk, without some of their positions.

use serde_json::Value;

use super::{Growth, int, trunk::Attachment};
use crate::{
    density::LoadError,
    feature::{invalid, offset_by},
    provider::IntProvider,
    random::RandomSource,
};

#[derive(Debug)]
pub(super) struct Foliage {
    radius: IntProvider,
    offset: IntProvider,
    shape: Shape,
}

#[derive(Debug)]
enum Shape {
    /// These three and `Jungle` have their height.
    Blob(i32),
    Fancy(i32),
    Bush(i32),
    /// With how much of the trunk it leaves bare.
    Spruce(IntProvider),
    /// With its height.
    Pine(IntProvider),
    Acacia,
    DarkOak,
    Jungle(i32),
    /// With the height of its crown.
    MegaPine(IntProvider),
    Cherry(Box<Cherry>),
    Poplar {
        height: Box<IntProvider>,
        /// How often a block is left out along the sides.
        hole: f32,
    },
    /// Leaves put here and there around the attachment.
    RandomSpread {
        height: Box<IntProvider>,
        attempts: i32,
    },
}

#[derive(Debug)]
struct Cherry {
    height: IntProvider,
    /// How often a block is left out at the side of the lower wide row, and at a corner.
    bottom_hole: f32,
    corner_hole: f32,
    /// How often a leaf hangs under an edge, and a second one under it.
    hanging: f32,
    longer: f32,
}

impl Foliage {
    /// `None` for a placer which is not written.
    pub(super) fn from_json(json: &Value) -> Result<Option<Self>, LoadError> {
        let provider = |key: &str, most: i32| {
            let within = |p: &IntProvider| p.bounds()[0] >= 0 && p.bounds()[1] <= most;
            match IntProvider::from_json(&json[key]).filter(within) {
                Some(provider) => Ok(provider),
                None => invalid(format!("tree: invalid {key} of the foliage")),
            }
        };
        let height = || int(&json["height"], 0, 16, "height");
        let chance = |key: &str| {
            let chance = json[key].as_f64().map(|c| c as f32);
            match chance.filter(|c| (0.0..=1.0).contains(c)) {
                Some(chance) => Ok(chance),
                None => invalid(format!("tree: invalid {key}")),
            }
        };
        let shape = match crate::feature::kind(json)? {
            "blob_foliage_placer" => Shape::Blob(height()?),
            "fancy_foliage_placer" => Shape::Fancy(height()?),
            "bush_foliage_placer" => Shape::Bush(height()?),
            "spruce_foliage_placer" => Shape::Spruce(provider("trunk_height", 24)?),
            "pine_foliage_placer" => Shape::Pine(provider("height", 24)?),
            "acacia_foliage_placer" => Shape::Acacia,
            "dark_oak_foliage_placer" => Shape::DarkOak,
            "jungle_foliage_placer" => Shape::Jungle(height()?),
            "mega_pine_foliage_placer" => Shape::MegaPine(provider("crown_height", 24)?),
            "cherry_foliage_placer" => {
                let height = provider("height", 16)?;
                if height.bounds()[0] < 4 {
                    return invalid("tree: invalid height of the foliage");
                }
                Shape::Cherry(Box::new(Cherry {
                    height,
                    bottom_hole: chance("wide_bottom_layer_hole_chance")?,
                    corner_hole: chance("corner_hole_chance")?,
                    hanging: chance("hanging_leaves_chance")?,
                    longer: chance("hanging_leaves_extension_chance")?,
                }))
            }
            "poplar_foliage_placer" => {
                let height = provider("height", 16)?;
                if height.bounds()[0] < 5 {
                    return invalid("tree: invalid height of the foliage");
                }
                Shape::Poplar {
                    height: Box::new(height),
                    hole: chance("side_hole_chance")?,
                }
            }
            "random_spread_foliage_placer" => {
                let within = |p: &IntProvider| p.bounds()[0] >= 1 && p.bounds()[1] <= 512;
                let height = IntProvider::from_json(&json["foliage_height"]).filter(within);
                let Some(height) = height else {
                    return invalid("tree: invalid foliage_height");
                };
                let attempts = int(&json["leaf_placement_attempts"], 0, 256, "attempts")?;
                // Vanilla reads a radius of 0 too, and fails when it draws in it, which
                // it does at each attempt.
                if attempts > 0 && provider("radius", 16)?.bounds()[0] < 1 {
                    return invalid("tree: invalid radius of the foliage");
                }
                Shape::RandomSpread {
                    height: Box::new(height),
                    attempts,
                }
            }
            other => return invalid(format!("unknown foliage placer {other}")),
        };
        Ok(Some(Self {
            radius: provider("radius", 16)?,
            offset: provider("offset", 16)?,
            shape,
        }))
    }

    /// `foliageHeight`.
    pub(super) fn height(&self, random: &mut impl RandomSource, tree_height: i32) -> i32 {
        match &self.shape {
            Shape::Blob(h) | Shape::Fancy(h) | Shape::Bush(h) | Shape::Jungle(h) => *h,
            Shape::Spruce(bare) => 4.max(tree_height - bare.sample(random)),
            Shape::Pine(height) | Shape::MegaPine(height) => height.sample(random),
            Shape::Acacia => 0,
            Shape::DarkOak => 4,
            Shape::Cherry(cherry) => cherry.height.sample(random),
            Shape::Poplar { height, .. } | Shape::RandomSpread { height, .. } => {
                height.sample(random)
            }
        }
    }

    /// `foliageRadius`; `trunk_height` is what the foliage leaves of the tree.
    pub(super) fn radius(&self, random: &mut impl RandomSource, trunk_height: i32) -> i32 {
        let radius = self.radius.sample(random);
        match self.shape {
            Shape::Pine(_) => radius + random.next_int_bounded((trunk_height + 1).max(1)),
            _ => radius,
        }
    }

    /// The most blocks looked at for one attachment, for a tree of at most
    /// `tree_height`: the rows, each a square.
    pub(super) fn most(&self, tree_height: i32) -> u64 {
        let radius = self.radius.bounds()[1];
        let offset = self.offset.bounds()[1];
        let (rows, radius) = match &self.shape {
            Shape::RandomSpread { attempts, .. } => return *attempts as u64,
            Shape::Blob(h) => (h + 1, radius + h / 2 + 1),
            Shape::Fancy(h) => (h + 1, radius + 1),
            Shape::Bush(h) | Shape::Jungle(h) => (h + 3, radius + h + 4),
            Shape::Spruce(_) => (offset + tree_height.max(4) + 1, radius + 1),
            Shape::Pine(h) => (h.bounds()[1] + 1, radius + tree_height + 1),
            Shape::Acacia => (3, radius + 1),
            Shape::DarkOak => (4, radius + 4),
            Shape::MegaPine(h) => (h.bounds()[1] + 1, radius + 5),
            // The hanging leaves are a few in each of two rows more.
            Shape::Cherry(cherry) => (cherry.height.bounds()[1] + 4, radius + 1),
            // The logs put in the leaves are a few in one row more, and the lowest row
            // has a radius of 1 where the radius drawn is 0.
            Shape::Poplar { height, .. } => (height.bounds()[1] + 3, radius.max(2)),
        };
        (rows as u64).saturating_mul((2 * radius as u64 + 2).pow(2))
    }

    /// `createFoliage`.
    pub(super) fn create(
        &self,
        tree: &mut Growth<'_, '_, '_>,
        random: &mut impl RandomSource,
        end: Attachment,
        height: i32,
        radius: i32,
    ) {
        let offset = self.offset.sample(random);
        let wide = radius + end.radius_offset;
        // The row `y` blocks above `from`, `radius` blocks around the trunk.
        let mut row = |random: &mut _, from: [i32; 3], radius: i32, y: i32| {
            self.row(tree, random, from, radius, y, end.double);
        };
        match self.shape {
            Shape::RandomSpread { attempts, .. } => {
                let bounds = [radius, height, radius];
                for _ in 0..attempts {
                    let away = bounds.map(|bound| spread(random, bound));
                    tree.place_leaf(random, offset_by(end.pos, away));
                }
            }
            Shape::Poplar { hole, .. } => {
                let from = offset_by(end.pos, [0, offset, 0]);
                self::poplar(tree, random, from, wide - 1, height, hole, end.double);
            }
            Shape::Cherry(ref cherry) => {
                let from = offset_by(end.pos, [0, offset, 0]);
                let (wide, double) = (wide - 1, end.double);
                self.row(tree, random, from, wide - 2, height - 3, double);
                self.row(tree, random, from, wide - 1, height - 4, double);
                for y in (0..=height - 5).rev() {
                    self.row(tree, random, from, wide, y, double);
                }
                for (radius, y) in [(wide, -1), (wide - 1, -2)] {
                    self.row(tree, random, from, radius, y, double);
                    self.hang(tree, random, cherry, from, radius, y, double);
                }
            }
            Shape::Blob(_) => {
                for y in (offset - height..=offset).rev() {
                    row(random, end.pos, (wide - 1 - y / 2).max(0), y);
                }
            }
            Shape::Fancy(_) => {
                for y in (offset - height..=offset).rev() {
                    let middle = y != offset && y != offset - height;
                    row(random, end.pos, radius + i32::from(middle), y);
                }
            }
            Shape::Bush(_) => {
                for y in (offset - height..=offset).rev() {
                    row(random, end.pos, wide - 1 - y, y);
                }
            }
            Shape::Spruce(_) => {
                let mut current = random.next_int_bounded(2);
                let [mut most, mut least] = [1, 0];
                for y in (-height..=offset).rev() {
                    row(random, end.pos, current, y);
                    if current >= most {
                        current = least;
                        least = 1;
                        most = (most + 1).min(wide);
                    } else {
                        current += 1;
                    }
                }
            }
            Shape::Pine(_) => {
                let mut current = 0;
                for y in (offset - height..=offset).rev() {
                    row(random, end.pos, current, y);
                    if current >= 1 && y == offset - height + 1 {
                        current -= 1;
                    } else if current < wide {
                        current += 1;
                    }
                }
            }
            Shape::Acacia => {
                let from = offset_by(end.pos, [0, offset, 0]);
                row(random, from, wide, -1 - height);
                row(random, from, radius - 1, -height);
                row(random, from, wide - 1, 0);
            }
            Shape::DarkOak => {
                let from = offset_by(end.pos, [0, offset, 0]);
                if end.double {
                    row(random, from, radius + 2, -1);
                    row(random, from, radius + 3, 0);
                    row(random, from, radius + 2, 1);
                    if random.next_bool() {
                        row(random, from, radius, 2);
                    }
                } else {
                    row(random, from, radius + 2, -1);
                    row(random, from, radius + 1, 0);
                }
            }
            Shape::Jungle(_) => {
                let rows = if end.double {
                    height
                } else {
                    1 + random.next_int_bounded(2)
                };
                for y in (offset - rows..=offset).rev() {
                    row(random, end.pos, wide + 1 - y, y);
                }
            }
            Shape::MegaPine(_) => {
                let [x, top, z] = end.pos;
                let mut previous = 0;
                for level in top - height + offset..=top + offset {
                    let y = top - level;
                    // Not a number at no height, which rounds to nothing.
                    let spread = (y as f32 / height as f32 * 3.5).floor() as i32;
                    let smooth = wide.saturating_add(spread);
                    let jagged = y > 0 && smooth == previous && level & 1 == 0;
                    row(
                        random,
                        [x, level, z],
                        smooth.saturating_add(i32::from(jagged)),
                        0,
                    );
                    previous = smooth;
                }
            }
        }
    }

    /// `placeLeavesRowWithHangingLeavesBelow`, after the row: along each of its edges,
    /// a leaf or two under the leaves of this tree.
    #[allow(clippy::too_many_arguments)]
    fn hang(
        &self,
        tree: &mut Growth<'_, '_, '_>,
        random: &mut impl RandomSource,
        cherry: &Cherry,
        from: [i32; 3],
        radius: i32,
        y: i32,
        double: bool,
    ) {
        let wider = i32::from(double);
        let trunk = offset_by(from, [0, -1, 0]);
        // North, east, south and west, each with the edge clockwise of it.
        for (along, to_edge) in [
            ([0, -1], [1, 0]),
            ([1, 0], [0, 1]),
            ([0, 1], [-1, 0]),
            ([-1, 0], [0, -1]),
        ] {
            let out = radius
                + if to_edge[0] + to_edge[1] > 0 {
                    wider
                } else {
                    0
                };
            for step in -radius..radius + wider {
                let x = to_edge[0] * out + along[0] * step;
                let z = to_edge[1] * out + along[1] * step;
                let pos = offset_by(from, [x, y - 1, z]);
                if !tree.has_leaf(offset_by(pos, [0, 1, 0])) {
                    continue;
                }
                // `tryPlaceExtension`: within six blocks of the trunk.
                let mut extend = |random: &mut _, pos: [i32; 3], chance: f32| {
                    let far = (0..3).map(|a| (pos[a] - trunk[a]).abs()).sum::<i32>() >= 7;
                    !far && RandomSource::next_float(random) <= chance
                        && tree.place_leaf(random, pos)
                };
                if extend(random, pos, cherry.hanging) {
                    extend(random, offset_by(pos, [0, -1, 0]), cherry.longer);
                }
            }
        }
    }

    /// `placeLeavesRow`.
    fn row(
        &self,
        tree: &mut Growth<'_, '_, '_>,
        random: &mut impl RandomSource,
        from: [i32; 3],
        radius: i32,
        y: i32,
        double: bool,
    ) {
        if radius < 0 {
            return;
        }
        let wider = i32::from(double);
        for dx in -radius..=radius + wider {
            for dz in -radius..=radius + wider {
                if !self.skips(random, [dx, y, dz], radius, double) {
                    tree.place_leaf(random, offset_by(from, [dx, y, dz]));
                }
            }
        }
    }

    /// `shouldSkipLocationSigned`, then `shouldSkipLocation`.
    fn skips(
        &self,
        random: &mut impl RandomSource,
        [x, y, z]: [i32; 3],
        radius: i32,
        double: bool,
    ) -> bool {
        // The corner which a wide dark oak rounds.
        let outer = |d: i32| d == -radius || d >= radius;
        if matches!(self.shape, Shape::DarkOak) && y == 0 && double && outer(x) && outer(z) {
            return true;
        }
        // The distance to the nearest of the columns of the trunk.
        let near = |d: i32| {
            if double {
                d.abs().min((d - 1).abs())
            } else {
                d.abs()
            }
        };
        let [x, z] = [near(x), near(z)];
        let corner = x == radius && z == radius;
        let round = || x * x + z * z > radius * radius;
        match self.shape {
            Shape::Blob(_) => corner && (random.next_int_bounded(2) == 0 || y == 0),
            Shape::Bush(_) => corner && random.next_int_bounded(2) == 0,
            Shape::Fancy(_) => {
                let [x, z] = [x, z].map(|d| d as f32 + 0.5);
                x * x + z * z > (radius * radius) as f32
            }
            Shape::Spruce(_) | Shape::Pine(_) => corner && radius > 0,
            Shape::Acacia if y == 0 => (x > 1 || z > 1) && x != 0 && z != 0,
            Shape::Acacia => corner && radius > 0,
            Shape::DarkOak if y == -1 && !double => corner,
            Shape::DarkOak => y == 1 && x + z > radius * 2 - 2,
            Shape::Jungle(_) | Shape::MegaPine(_) => x + z >= 7 || round(),
            // They leave out no block of a row: they have none, or rows of their own.
            Shape::Poplar { .. } | Shape::RandomSpread { .. } => false,
            Shape::Cherry(ref cherry) => {
                if y == -1
                    && (x == radius || z == radius)
                    && random.next_float() < cherry.bottom_hole
                {
                    return true;
                }
                let mut hole = || random.next_float() < cherry.corner_hole;
                if radius > 2 {
                    corner || x + z > radius * 2 - 2 && hole()
                } else {
                    corner && hole()
                }
            }
        }
    }
}

/// `PoplarFoliagePlacer.createFoliage`: rows cut as a rhombus, two of whose corners, on
/// one diagonal or the other, are cut deeper.
fn poplar(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    from: [i32; 3],
    radius: i32,
    height: i32,
    hole: f32,
    double: bool,
) {
    let wider = i32::from(double);
    let flip = random.next_bool();
    // The two rows under the top one are narrower at their edges.
    let partial = |y: i32| y == height - 1 || y == height - 2;
    // How far from the trunk a row reaches, counted along both sides.
    let reach = |radius: i32, [dx, dz]: [i32; 2], y: i32| {
        let product = dx.signum() * dz.signum();
        let deep = if flip { product > 0 } else { product < 0 };
        let cut = if deep {
            radius - 1
        } else {
            radius + i32::from(partial(y))
        };
        radius * 2 - cut
    };
    let across = |radius: i32| {
        (-radius..=radius + wider)
            .flat_map(move |dx| (-radius..=radius + wider).map(move |dz| [dx, dz]))
    };
    let row = |tree: &mut Growth<'_, '_, '_>, random: &mut _, radius: i32, y: i32| {
        for [dx, dz] in across(radius) {
            if partial(y) && (dx.abs() == radius || dz.abs() == radius) {
                continue;
            }
            let side = i32::from(RandomSource::next_float(random) <= hole);
            if dx.abs() + dz.abs() <= reach(radius, [dx, dz], y) - side {
                tree.place_leaf(random, offset_by(from, [dx, y, dz]));
            }
        }
    };
    for (radius, y) in [(radius - 2, 1), (radius - 1, 2), (radius - 1, 3)] {
        row(tree, random, radius, height - y);
    }
    for y in (1..=height - 4).rev() {
        row(tree, random, radius, y);
    }
    // Logs among the leaves of the lowest wide row, on the two lines through the trunk.
    let y = height - 4;
    for [dx, dz] in across(radius) {
        let within = dx.abs() + dz.abs() <= reach(radius, [dx, dz], y) - 2;
        let line = dz == 0 && radius - dx.abs() >= 4 || dx == 0 && radius - dz.abs() >= 4;
        if within && line {
            let axis = if dz == 0 { "x" } else { "z" };
            tree.leaf_to_log(random, offset_by(from, [dx, y, dz]), axis);
        }
    }
    row(tree, random, radius - 1, 0);
    row(tree, random, (radius - 2).clamp(1, 2), -1);
}

/// A distance either way, under `bound` and more often short than long.
fn spread(random: &mut impl RandomSource, bound: i32) -> i32 {
    let first = random.next_int_bounded(bound);
    first - random.next_int_bounded(bound)
}
