//! The trunk placers (`TrunkPlacer` and its subclasses): they set the logs and say
//! where the foliage goes.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{Growth, int};
use crate::{
    density::LoadError,
    feature::{
        invalid, offset_by,
        predicate::{holders, in_block_tag},
    },
    mth,
    provider::IntProvider,
    random::RandomSource,
};

/// `Direction.Plane.HORIZONTAL`: north, east, south, west.
const HORIZONTAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

/// Where foliage is put (`FoliagePlacer.FoliageAttachment`).
#[derive(Clone, Copy, Debug)]
pub(super) struct Attachment {
    pub(super) pos: [i32; 3],
    /// Added to the radius of the foliage.
    pub(super) radius_offset: i32,
    /// On a trunk two blocks wide.
    pub(super) double: bool,
}

#[derive(Debug)]
pub(super) struct Trunk {
    base: i32,
    random: [i32; 2],
    shape: Shape,
}

#[derive(Debug)]
enum Shape {
    /// With its width.
    Straight(IntProvider),
    Fancy,
    Forking,
    DarkOak,
    Giant,
    MegaJungle,
    Cherry(Box<Cherry>),
    Poplar {
        /// Where the branches are, below the top, and how many they are.
        above: IntProvider,
        count: IntProvider,
    },
    Bending {
        /// The leaves begin this far up the trunk.
        leaves_from: i32,
        /// How far it goes on sideways at its top.
        bend: IntProvider,
    },
    /// `upwards_branching_trunk_placer`.
    Branching(Box<Branching>),
}

/// A trunk with one to three branches which end above it.
#[derive(Debug)]
struct Cherry {
    count: IntProvider,
    length: IntProvider,
    /// Where the first branch leaves the trunk, below its top.
    start: [i32; 2],
    end: IntProvider,
}

impl Cherry {
    fn from_json(json: &Value) -> Result<Self, LoadError> {
        let provider = |key: &str, least: i32, most: i32| {
            let within = |p: &IntProvider| p.bounds()[0] >= least && p.bounds()[1] <= most;
            match IntProvider::from_json(&json[key]).filter(within) {
                Some(provider) => Ok(provider),
                None => invalid(format!("tree: invalid {key}")),
            }
        };
        let start = &json["branch_start_offset_from_top"];
        let bound = |key: &str| int(&start[key], -16, 0, "branch_start_offset_from_top");
        let start = [bound("min_inclusive")?, bound("max_inclusive")?];
        // Two branches need two heights to start from.
        if start[0] >= start[1] {
            return invalid("tree: invalid branch_start_offset_from_top");
        }
        Ok(Self {
            count: provider("branch_count", 1, 3)?,
            length: provider("branch_horizontal_length", 2, 16)?,
            start,
            end: provider("branch_end_offset_from_top", -16, 16)?,
        })
    }
}

impl Trunk {
    /// `None` for a placer which is not written.
    pub(super) fn from_json(json: &Value) -> Result<Option<Self>, LoadError> {
        let shape = match crate::feature::kind(json)? {
            "straight_trunk_placer" => {
                let width = match json.get("trunk_width") {
                    None => Some(IntProvider::Constant(1)),
                    Some(width) => IntProvider::from_json(width).filter(|w| w.bounds()[0] > 0),
                };
                let Some(width) = width else {
                    return invalid("tree: invalid trunk_width");
                };
                Shape::Straight(width)
            }
            "fancy_trunk_placer" => Shape::Fancy,
            "forking_trunk_placer" => Shape::Forking,
            "dark_oak_trunk_placer" => Shape::DarkOak,
            "giant_trunk_placer" => Shape::Giant,
            "mega_jungle_trunk_placer" => Shape::MegaJungle,
            "cherry_trunk_placer" => Shape::Cherry(Box::new(Cherry::from_json(json)?)),
            "poplar_trunk_placer" => {
                let provider = |key: &str, least: i32, most: i32| {
                    let within = |p: &IntProvider| p.bounds()[0] >= least && p.bounds()[1] <= most;
                    match IntProvider::from_json(&json[key]).filter(within) {
                        Some(provider) => Ok(provider),
                        None => invalid(format!("tree: invalid {key}")),
                    }
                };
                Shape::Poplar {
                    above: provider("trunk_height_above_branches", 0, 8)?,
                    count: provider("branch_amount", 1, 4)?,
                }
            }
            "bending_trunk_placer" => {
                let leaves_from = match json.get("min_height_for_leaves") {
                    None => 1,
                    Some(value) => int(value, 1, i32::MAX, "min_height_for_leaves")?,
                };
                let within = |p: &IntProvider| p.bounds()[0] >= 1 && p.bounds()[1] <= 64;
                let Some(bend) = IntProvider::from_json(&json["bend_length"]).filter(within) else {
                    return invalid("tree: invalid bend_length");
                };
                Shape::Bending { leaves_from, bend }
            }
            "upwards_branching_trunk_placer" => {
                Shape::Branching(Box::new(Branching::from_json(json)?))
            }
            other => return invalid(format!("unknown trunk placer {other}")),
        };
        let number = |key: &str, most| int(&json[key], 0, most, key);
        Ok(Some(Self {
            base: number("base_height", 32)?,
            random: [number("height_rand_a", 24)?, number("height_rand_b", 24)?],
            shape,
        }))
    }

    pub(super) fn height(&self, random: &mut impl RandomSource) -> i32 {
        let [a, b] = self.random.map(|r| random.next_int_bounded(r + 1));
        self.base + a + b
    }

    pub(super) fn base_height(&self) -> i32 {
        self.base
    }

    pub(super) fn tallest(&self) -> i32 {
        self.base + self.random[0] + self.random[1]
    }

    /// The most blocks it looks at.
    pub(super) fn cost(&self) -> u64 {
        let height = self.tallest() as u64 + 1;
        match &self.shape {
            Shape::Straight(width) => {
                let width = width.bounds()[1].unsigned_abs() as u64;
                width.saturating_mul(width).saturating_mul(height)
            }
            // Each branch is checked, then built.
            Shape::Fancy => height * height * 4 + 64,
            Shape::Forking => height * 2 + 8,
            // Each block is looked at before it is set, then as it is set.
            Shape::DarkOak => height * 5 + 64,
            Shape::Giant => height * 8 + 64,
            Shape::MegaJungle => height * 12 + 64,
            // The trunk, then two branches of at most 18 logs across and 32 and the
            // height up or down.
            Shape::Cherry(_) => height * 3 + 128,
            Shape::Poplar { .. } => height + 8,
            // The trunk, then at most 65 logs of the bend and what is under it.
            Shape::Bending { .. } => height + 72,
            // The trunk, and a branch at each of its levels.
            Shape::Branching(placer) => height + height * placer.limb(height),
        }
    }

    /// The most attachments it gives.
    pub(super) fn most_ends(&self) -> usize {
        let height = self.tallest() as usize;
        match &self.shape {
            Shape::Straight(_) | Shape::Giant | Shape::Poplar { .. } => 1,
            Shape::Forking => 2,
            Shape::DarkOak => 13,
            Shape::Cherry(_) => 3,
            Shape::MegaJungle => height / 4 + 2,
            Shape::Fancy => height + 1,
            Shape::Bending { bend, .. } => height + bend.bounds()[1] as usize + 1,
            // Each log of each branch, two more at its tip, and the top of the trunk.
            Shape::Branching(placer) => height * (placer.limb(height as u64) as usize + 2) + 1,
        }
    }

    /// What this trunk passes through which others do not.
    pub(super) fn passes(&self, state: BlockState) -> bool {
        match &self.shape {
            Shape::Branching(placer) => in_block_tag(&placer.through, state),
            _ => false,
        }
    }

    /// `placeTrunk`.
    pub(super) fn place(
        &self,
        tree: &mut Growth<'_, '_, '_>,
        random: &mut impl RandomSource,
        height: i32,
        origin: [i32; 3],
    ) -> Vec<Attachment> {
        match &self.shape {
            Shape::Straight(width) => straight(tree, random, height, origin, width),
            Shape::Fancy => fancy(tree, random, height, origin),
            Shape::Forking => forking(tree, random, height, origin),
            Shape::DarkOak => dark_oak(tree, random, height, origin),
            Shape::Giant => vec![giant(tree, random, height, origin)],
            Shape::MegaJungle => mega_jungle(tree, random, height, origin),
            Shape::Cherry(placer) => cherry(tree, random, height, origin, placer),
            Shape::Poplar { above, count } => poplar(tree, random, height, origin, [above, count]),
            Shape::Bending { leaves_from, bend } => {
                bending(tree, random, height, origin, *leaves_from, bend)
            }
            Shape::Branching(placer) => branching(tree, random, height, origin, placer),
        }
    }
}

#[derive(Debug)]
struct Branching {
    /// The chance of a branch at each log.
    chance: f32,
    steps: IntProvider,
    length: IntProvider,
    /// What the logs may take the place of, besides what any trunk may.
    through: Vec<u16>,
}

impl Branching {
    fn from_json(json: &Value) -> Result<Self, LoadError> {
        let provider = |key: &str, least: i32| {
            let within = |p: &IntProvider| p.bounds()[0] >= least;
            match IntProvider::from_json(&json[key]).filter(within) {
                Some(provider) => Ok(provider),
                None => invalid(format!("tree: invalid {key}")),
            }
        };
        let chance = json["place_branch_per_log_probability"].as_f64();
        let Some(chance) = chance.filter(|c| (0.0..=1.0).contains(c)) else {
            return invalid("tree: invalid place_branch_per_log_probability");
        };
        let block = |name: &str| Block::from_name(name).map(Block::id);
        let mut through = holders(&json["can_grow_through"], "minecraft:block", block)?;
        through.sort_unstable();
        Ok(Self {
            chance: chance as f32,
            steps: provider("extra_branch_steps", 1)?,
            length: provider("extra_branch_length", 0)?,
            through,
        })
    }

    /// The most logs of a branch of a trunk of `height`.
    fn limb(&self, height: u64) -> u64 {
        height.min(self.steps.bounds()[1].max(0) as u64)
    }
}

/// A straight trunk with branches which step out and up.
fn branching(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    height: i32,
    [x, y, z]: [i32; 3],
    placer: &Branching,
) -> Vec<Attachment> {
    let mut ends = Vec::new();
    for level in 0..height {
        let up = y.wrapping_add(level);
        let put = tree.place_log(random, [x, up, z], None);
        if level == height - 1 {
            ends.push(attachment([x, up.wrapping_add(1), z], 0, false));
        } else if put && random.next_float() < placer.chance {
            let side = HORIZONTAL[random.next_int_bounded(4) as usize];
            // Where the branch leaves the trunk, above this log.
            let long = placer.length.sample(random);
            let from = long.wrapping_sub(placer.length.sample(random));
            let from = from.wrapping_sub(1).max(0);
            let steps = placer.steps.sample(random).max(0) as usize;
            let levels = (from..height).take(steps);
            offshoot(tree, random, [x, up, z], side, from, levels, &mut ends);
        }
    }
    ends
}

/// One branch of the trunk at `root`: a step out at each level from the first.
fn offshoot(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    [mut x, y, mut z]: [i32; 3],
    [dx, dz]: [i32; 2],
    from: i32,
    levels: impl Iterator<Item = i32>,
    ends: &mut Vec<Attachment>,
) {
    let mut tip = y.wrapping_add(from);
    for level in levels.filter(|&level| level >= 1) {
        (x, z) = (x.wrapping_add(dx), z.wrapping_add(dz));
        tip = y.wrapping_add(level);
        let pos = [x, tip, z];
        if tree.place_log(random, pos, None) {
            tip = tip.wrapping_add(1);
        }
        ends.push(attachment(pos, 0, false));
    }
    // A branch which rose carries leaves at its tip and two blocks under it.
    if tip.wrapping_sub(y) > 1 {
        ends.push(attachment([x, tip, z], 0, false));
        ends.push(attachment([x, tip.wrapping_sub(2), z], 0, false));
    }
}

fn attachment(pos: [i32; 3], radius_offset: i32, double: bool) -> Attachment {
    Attachment {
        pos,
        radius_offset,
        double,
    }
}

/// The blocks under a trunk of two by two.
fn below_square(tree: &mut Growth<'_, '_, '_>, random: &mut impl RandomSource, origin: [i32; 3]) {
    for [x, z] in [[0, 0], [1, 0], [0, 1], [1, 1]] {
        tree.place_below(random, offset_by(origin, [x, -1, z]));
    }
}

fn straight(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    height: i32,
    origin: [i32; 3],
    width: &IntProvider,
) -> Vec<Attachment> {
    let width = width.sample(random);
    let corner = offset_by(origin, [-((width - 1) / 2), 0, -((width - 1) / 2)]);
    let square = || (0..width).flat_map(move |z| (0..width).map(move |x| [x, z]));
    for [x, z] in square() {
        tree.place_below(random, offset_by(corner, [x, -1, z]));
    }
    for y in 0..height {
        for [x, z] in square() {
            tree.place_log(random, offset_by(corner, [x, y, z]), None);
        }
    }
    vec![attachment(offset_by(corner, [0, height, 0]), 0, width == 2)]
}

/// The places of a column, one a level from `origin` up, which moves one block `way` at
/// each level from `from` on, `steps` times at most.
fn leaning(
    origin: [i32; 3],
    way: [i32; 2],
    from: i32,
    steps: i32,
) -> impl Iterator<Item = [i32; 3]> {
    (0..).map(move |level: i32| {
        let taken = (level - from.max(0) + 1).clamp(0, steps);
        offset_by(origin, [way[0] * taken, level, way[1] * taken])
    })
}

/// Sets logs at `places`, which go up, and gives the foliage above the highest one which
/// took, over the column where they end.
fn crowned(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    places: impl Iterator<Item = [i32; 3]>,
    radius_offset: i32,
) -> Option<Attachment> {
    let (mut over, mut end) = (None, [0, 0]);
    for [x, y, z] in places {
        end = [x, z];
        if tree.place_log(random, [x, y, z], None) {
            over = Some(y + 1);
        }
    }
    over.map(|y| attachment([end[0], y, end[1]], radius_offset, false))
}

/// A trunk which leans near its top, and maybe a second limb which leaves it another way.
fn forking(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    height: i32,
    origin: [i32; 3],
) -> Vec<Attachment> {
    tree.place_below(random, offset_by(origin, [0, -1, 0]));
    let lean = random.next_int_bounded(4) as usize;
    let lean_from = height - random.next_int_bounded(4) - 1;
    let steps = 3 - random.next_int_bounded(3);
    let trunk = leaning(origin, HORIZONTAL[lean], lean_from, steps);
    let mut ends = Vec::new();
    ends.extend(crowned(tree, random, trunk.take(height as usize), 1));
    let side = random.next_int_bounded(4) as usize;
    if side == lean {
        return ends;
    }
    let first = lean_from - random.next_int_bounded(2) - 1;
    let length = 1 + random.next_int_bounded(3);
    let [dx, dz] = HORIZONTAL[side];
    // The limb starts a level up the trunk at the lowest, then moves out at each level.
    let limb = (first..height)
        .take(length as usize)
        .filter(|&level| level >= 1)
        .zip(1..)
        .map(|(level, out)| offset_by(origin, [dx * out, level, dz * out]));
    ends.extend(crowned(tree, random, limb, 0));
    ends
}

/// A leaning trunk of two by two, with short stubs of logs hanging around its top.
fn dark_oak(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    height: i32,
    origin: [i32; 3],
) -> Vec<Attachment> {
    below_square(tree, random, origin);
    let way = HORIZONTAL[random.next_int_bounded(4) as usize];
    let lean_from = height - random.next_int_bounded(4);
    let steps = 2 - random.next_int_bounded(3);
    let [x, y, z] = origin;
    let top = y + height - 1;
    let mut over = [x, z];
    for pos in leaning(origin, way, lean_from, steps).take(height as usize) {
        over = [pos[0], pos[2]];
        if tree.is_air_or_leaves(pos) {
            for [dx, dz] in [[0, 0], [1, 0], [0, 1], [1, 1]] {
                tree.place_log(random, offset_by(pos, [dx, 0, dz]), None);
            }
        }
    }
    let mut ends = vec![attachment([over[0], top, over[1]], 0, true)];
    // The stubs stand by the foot of the trunk, however far its top has leant.
    let square = 0..=1;
    let around = (-1..=2).flat_map(|dx| (-1..=2).map(move |dz| [dx, dz]));
    for [dx, dz] in around.filter(|[dx, dz]| !(square.contains(dx) && square.contains(dz))) {
        // One place in three grows one.
        if random.next_int_bounded(3) > 0 {
            continue;
        }
        let length = 2 + random.next_int_bounded(3);
        for below in 1..=length {
            tree.place_log(random, [x + dx, top - below, z + dz], None);
        }
        ends.push(attachment([x + dx, top, z + dz], 0, false));
    }
    ends
}

fn giant(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    height: i32,
    origin: [i32; 3],
) -> Attachment {
    below_square(tree, random, origin);
    for up in 0..height {
        // The top has one log of the four.
        let logs = if up < height - 1 { 4 } else { 1 };
        for [x, z] in [[0, 0], [1, 0], [1, 1], [0, 1]].into_iter().take(logs) {
            let pos = offset_by(origin, [x, up, z]);
            if tree.is_free(pos) {
                tree.place_log(random, pos, None);
            }
        }
    }
    attachment(offset_by(origin, [0, height, 0]), 0, true)
}

fn mega_jungle(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    height: i32,
    origin: [i32; 3],
) -> Vec<Attachment> {
    let mut ends = vec![giant(tree, random, height, origin)];
    let mut branch = height - 2 - random.next_int_bounded(4);
    while branch > height / 2 {
        let angle = random.next_float() * (std::f64::consts::TAU as f32);
        let mut end = [0, 0];
        for b in 0..5 {
            end = [mth::cos(angle), mth::sin(angle)].map(|d| (1.5 + d * b as f32) as i32);
            let pos = offset_by(origin, [end[0], branch - 3 + b / 2, end[1]]);
            tree.place_log(random, pos, None);
        }
        ends.push(attachment(
            offset_by(origin, [end[0], branch, end[1]]),
            -2,
            false,
        ));
        branch -= 2 + random.next_int_bounded(4);
    }
    ends
}

/// `makeLimb`: the straight line of logs from `from` to `to`, or with `build` false
/// whether it is free.
fn limb(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    from: [i32; 3],
    to: [i32; 3],
    build: bool,
) -> bool {
    if !build && from == to {
        return true;
    }
    let delta = [0, 1, 2].map(|a| to[a] - from[a]);
    let steps = delta.iter().fold(0, |most, d| most.max(d.abs()));
    // With no step these are not numbers, which round to nothing.
    let step = delta.map(|d| d as f32 / steps as f32);
    for i in 0..=steps {
        let pos = offset_by(from, step.map(|s| (0.5 + i as f32 * s).floor() as i32));
        if build {
            let [x, z] = [(pos[0] - from[0]).abs(), (pos[2] - from[2]).abs()];
            let axis = match x.max(z) {
                0 => "y",
                most if most == x => "x",
                _ => "z",
            };
            tree.place_log(random, pos, Some(axis));
        } else if !tree.is_free(pos) {
            return false;
        }
    }
    true
}

/// How far from the trunk of a fancy tree a branch may end, `level` blocks up a tree of
/// `height`: half the half-width of a circle as tall as the tree. Below three tenths of
/// the height there is none, which is -1.
fn crown_reach(height: i32, level: i32) -> f32 {
    let (whole, level) = (height as f32, level as f32);
    if level < whole * 0.3 {
        return -1.0;
    }
    let half = whole / 2.0;
    let from_middle = half - level;
    // Outside the circle the square is negative.
    (half * half - from_middle * from_middle).max(0.0).sqrt() * 0.5
}

fn fancy(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    trunk_height: i32,
    origin: [i32; 3],
) -> Vec<Attachment> {
    let height = trunk_height + 2;
    let straight = (f64::from(height) * 0.618).floor() as i32;
    tree.place_below(random, offset_by(origin, [0, -1, 0]));
    let top = origin[1] + straight;
    // Whether a branch so high above the ground is kept.
    let kept = |above: i32| f64::from(above) >= f64::from(height) * 0.2;
    // The end of each branch and the height where it leaves the trunk.
    let mut ends = vec![(offset_by(origin, [0, height - 5, 0]), top)];
    for y in (0..=height - 5).rev() {
        let reach = crown_reach(height, y);
        if reach < 0.0 {
            continue;
        }
        let radius = f64::from(reach) * (f64::from(random.next_float()) + 0.328);
        let angle = f64::from(random.next_float() * 2.0) * std::f64::consts::PI;
        let x = radius * pxfm::f_sin(angle) + 0.5;
        let z = radius * pxfm::f_cos(angle) + 0.5;
        let start = offset_by(origin, [x.floor() as i32, y - 1, z.floor() as i32]);
        if !limb(tree, random, start, offset_by(start, [0, 5, 0]), false) {
            continue;
        }
        let [dx, dz] = [origin[0] - start[0], origin[2] - start[2]];
        let base = f64::from(start[1]) - f64::from(dx * dx + dz * dz).sqrt() * 0.381;
        let base = if base > f64::from(top) {
            top
        } else {
            base as i32
        };
        if limb(tree, random, [origin[0], base, origin[2]], start, false) {
            ends.push((start, base));
        }
    }
    limb(
        tree,
        random,
        origin,
        offset_by(origin, [0, straight, 0]),
        true,
    );
    for &(end, base) in &ends {
        let from = [origin[0], base, origin[2]];
        if from != end && kept(base - origin[1]) {
            limb(tree, random, from, end, true);
        }
    }
    let ends = ends.into_iter().filter(|&(_, base)| kept(base - origin[1]));
    ends.map(|(end, _)| attachment(end, 0, false)).collect()
}

fn cherry(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    height: i32,
    origin: [i32; 3],
    placer: &Cherry,
) -> Vec<Attachment> {
    tree.place_below(random, offset_by(origin, [0, -1, 0]));
    let [least, most] = placer.start;
    let mut draw = |most: i32| {
        let below = least + random.next_int_bounded(most - least + 1);
        (height - 1 + below).max(0)
    };
    let first = draw(most);
    let mut second = draw(most - 1);
    if second >= first {
        second += 1;
    }
    let count = placer.count.sample(random);
    let trunk = match count {
        3 => height,
        2 => first.max(second) + 1,
        _ => first + 1,
    };
    for y in 0..trunk {
        tree.place_log(random, offset_by(origin, [0, y, 0]), None);
    }
    let mut ends = Vec::new();
    if count == 3 {
        ends.push(attachment(offset_by(origin, [0, trunk, 0]), 0, false));
    }
    let side = random.next_int_bounded(4) as usize;
    let branches = [(side, first), ((side + 2) % 4, second)];
    for &(side, start) in branches.iter().take(if count >= 2 { 2 } else { 1 }) {
        let [dx, dz] = HORIZONTAL[side];
        let axis = if dx == 0 { "z" } else { "x" };
        let end = height - 1 + placer.end.sample(random);
        let away = start < trunk - 1 || end < start;
        let length = placer.length.sample(random) + i32::from(away);
        let [x, y, z] = offset_by(origin, [dx * length, end, dz * length]);
        let mut at = offset_by(origin, [0, start, 0]);
        for _ in 0..if away { 2 } else { 1 } {
            at = offset_by(at, [dx, 0, dz]);
            tree.place_log(random, at, Some(axis));
        }
        let up = if y > at[1] { 1 } else { -1 };
        loop {
            let [across, rise] = [(x - at[0]).abs() + (z - at[2]).abs(), (y - at[1]).abs()];
            if across + rise == 0 {
                break;
            }
            let vertical = random.next_float() < rise as f32 / (across + rise) as f32;
            if vertical {
                at = offset_by(at, [0, up, 0]);
                tree.place_log(random, at, None);
            } else {
                at = offset_by(at, [dx, 0, dz]);
                tree.place_log(random, at, Some(axis));
            }
        }
        ends.push(attachment([x, y + 1, z], 0, false));
    }
    ends
}

/// A straight trunk with a ring of short branches where the crown begins.
fn poplar(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    height: i32,
    origin: [i32; 3],
    [above, count]: [&IntProvider; 2],
) -> Vec<Attachment> {
    tree.place_below(random, offset_by(origin, [0, -1, 0]));
    let crown = height - above.sample(random);
    for y in 0..height {
        let pos = offset_by(origin, [0, y, 0]);
        tree.place_log(random, pos, None);
        // `Direction.allShuffled` at every height: down, up, north, south, west, east.
        let mut sides = [None, None, Some(0), Some(2), Some(3), Some(1)];
        for i in (2..=sides.len()).rev() {
            sides.swap(i - 1, random.next_int_bounded(i as i32) as usize);
        }
        if y == crown - 1 {
            let branches = count.sample(random) as usize;
            for side in sides.into_iter().flatten().take(branches) {
                let [dx, dz] = HORIZONTAL[side];
                let axis = if dx == 0 { "z" } else { "x" };
                tree.place_log(random, offset_by(pos, [dx, 0, dz]), Some(axis));
            }
        }
    }
    vec![attachment(offset_by(origin, [0, crown, 0]), 0, false)]
}

/// A trunk which steps aside under its top, then goes on along the ground plan just over
/// it, with foliage along the way.
fn bending(
    tree: &mut Growth<'_, '_, '_>,
    random: &mut impl RandomSource,
    height: i32,
    origin: [i32; 3],
    leaves_from: i32,
    bend: &IntProvider,
) -> Vec<Attachment> {
    let [dx, dz] = HORIZONTAL[random.next_int_bounded(4) as usize];
    tree.place_below(random, offset_by(origin, [0, -1, 0]));
    // The place `aside` blocks from the column of the foot, `level` blocks up.
    let place = |aside: i32, level: i32| offset_by(origin, [dx * aside, level, dz * aside]);
    let mut aside = 0;
    let mut ends = Vec::new();
    for level in 0..height {
        // The highest level always steps aside, the one below it half the time.
        if level - random.next_int_bounded(2) >= height - 2 {
            aside += 1;
        }
        let pos = place(aside, level);
        tree.place_log(random, pos, None);
        if level >= leaves_from {
            ends.push(attachment(pos, 0, false));
        }
    }
    for further in 0..=bend.sample(random) {
        let pos = place(aside + further, height);
        tree.place_log(random, pos, None);
        ends.push(attachment(pos, 0, false));
    }
    ends
}
