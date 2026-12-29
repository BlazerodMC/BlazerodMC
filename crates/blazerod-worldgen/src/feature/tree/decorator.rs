//! The tree decorators (`TreeDecorator` and its subclasses), which run once the trunk and
//! the foliage are there. The blocks they set are not checked against the room of the
//! tree.

use std::{
    collections::{BTreeSet, HashSet},
    sync::Arc,
};

use blazerod_data::{Block, BlockState};
use serde_json::{Value, json};

use super::int;
use crate::{
    density::LoadError,
    feature::{
        Heightmap, Level, Loader, Nested, invalid, offset_by,
        patch::hash_order,
        predicate::{self, in_block_tag},
        state::StateProvider,
        survival::STEPS,
    },
    random::RandomSource,
    region::Region,
};

/// The greatest radius and height accepted for blocks put on the ground: vanilla accepts
/// any, and its own trees use at most 4.
const MOST_REACH: i32 = 64;

/// `Direction.Plane.HORIZONTAL` with their names: north, east, south, west.
const SIDES: [([i32; 3], &str); 4] = [
    ([0, 0, -1], "north"),
    ([1, 0, 0], "east"),
    ([0, 0, 1], "south"),
    ([-1, 0, 0], "west"),
];

#[derive(Debug)]
pub(super) enum Decorator {
    TrunkVine,
    /// With the probability of a vine at each side of a leaf.
    LeaveVine(f32),
    Cocoa(f32),
    Beehive(f32),
    ShelfMushroom(f32),
    CreakingHeart {
        probability: f32,
        logs: &'static [u16],
    },
    PaleMoss {
        leaves: f32,
        trunk: f32,
        ground: f32,
        /// `minecraft:pale_moss_patch`, placed where it is.
        patch: Arc<Nested>,
    },
    AlterGround(StateProvider),
    PlaceOnGround {
        tries: i32,
        radius: i32,
        height: i32,
        provider: StateProvider,
    },
    AttachedToLogs {
        probability: f32,
        provider: StateProvider,
        directions: Vec<[i32; 3]>,
    },
    AttachedToLeaves {
        probability: f32,
        /// No second one so near, across and up.
        apart: [i32; 2],
        /// The air needed beyond the leaf.
        room: i32,
        provider: StateProvider,
        directions: Vec<[i32; 3]>,
    },
}

/// Positions in the order vanilla's decorators see them: those of a Java `HashSet` of
/// them, then by height.
fn ordered(set: &[[i32; 3]]) -> Vec<[i32; 3]> {
    let mut list = hash_order(set);
    list.sort_by_key(|pos| pos[1]);
    list
}

/// What a tree gives its decorators (`TreeDecorator.Context`).
pub(super) struct Context<'r, 'a> {
    region: &'r mut Region<'a>,
    /// Sorted by height; the logs include what was put under the trunk.
    logs: Vec<[i32; 3]>,
    leaves: Vec<[i32; 3]>,
    roots: Vec<[i32; 3]>,
    /// What the decorators set.
    set: HashSet<[i32; 3]>,
}

impl Context<'_, '_> {
    /// Runs `decorators` over what was built, given as it was set; returns what they set.
    pub(super) fn run(
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        decorators: &[Decorator],
        [logs, leaves, roots]: [&[[i32; 3]]; 3],
    ) -> HashSet<[i32; 3]> {
        if decorators.is_empty() {
            return HashSet::new();
        }
        let mut context = Context {
            logs: ordered(logs),
            leaves: ordered(leaves),
            roots: ordered(roots),
            region,
            set: HashSet::new(),
        };
        for decorator in decorators {
            decorator.place(&mut context, random);
        }
        context.set
    }

    fn set(&mut self, pos: [i32; 3], state: BlockState) -> bool {
        self.set.insert(pos);
        self.region.set_block(pos, state, 19)
    }

    fn air(&self, pos: [i32; 3]) -> bool {
        self.region.block(pos).air()
    }

    /// A vine held by the block on its side `face`.
    fn vine(&mut self, pos: [i32; 3], face: &str) {
        let vine = Block::VINE.default_state();
        if let Some(vine) = vine.with_property(face, "true") {
            self.set(pos, vine);
        }
    }

    /// The lowest of what the tree stands on (`getLowestTrunkOrRootOfTree`): its logs,
    /// its roots, or both where they start at one height.
    fn base(&self) -> Vec<[i32; 3]> {
        let lowest = |list: &[[i32; 3]]| list.first().map(|pos| pos[1]);
        let (logs, roots) = (&self.logs[..], &self.roots[..]);
        let parts: [&[[i32; 3]]; 2] = if roots.is_empty() {
            [logs, &[]]
        } else if lowest(logs) == lowest(roots) {
            [logs, roots]
        } else {
            [&[], roots]
        };
        let all = || parts.into_iter().flatten().copied();
        let first = all().next().map(|pos| pos[1]);
        all().filter(|pos| Some(pos[1]) == first).collect()
    }
}

impl Decorator {
    /// `None` for a decorator which is not written.
    pub(super) fn from_json(json: &Value, loader: &mut Loader) -> Result<Option<Self>, LoadError> {
        let chance = |key: &str| match json[key].as_f64() {
            Some(p) if (0.0..=1.0).contains(&p) => Ok(p as f32),
            _ => invalid("tree: invalid probability of a decorator"),
        };
        let probability = || chance("probability");
        let provider = |key: &str| StateProvider::from_json(&json[key], loader);
        let directions = || {
            let step = |name: &Value| STEPS.iter().find(|(step, _)| name == step);
            let list = json["directions"]
                .as_array()
                .filter(|list| !list.is_empty());
            // Far more than six, with repeats as weights.
            let list = list.filter(|list| list.len() <= 64);
            let steps = list.and_then(|l| l.iter().map(|name| step(name).map(|s| s.1)).collect());
            steps.map_or_else(|| invalid("tree: invalid directions of a decorator"), Ok)
        };
        Ok(Some(match crate::feature::kind(json)? {
            "trunk_vine" => Self::TrunkVine,
            "leave_vine" => Self::LeaveVine(probability()?),
            "cocoa" => Self::Cocoa(probability()?),
            "beehive" => Self::Beehive(probability()?),
            "alter_ground" => Self::AlterGround(provider("provider")?),
            "place_on_ground" => {
                let number = |key: &str, default, least, most| match json.get(key) {
                    None => Ok(default),
                    Some(value) => int(value, least, most, key),
                };
                Self::PlaceOnGround {
                    tries: number("tries", 128, 1, i32::MAX)?,
                    radius: number("radius", 2, 0, MOST_REACH)?,
                    height: number("height", 1, 0, MOST_REACH)?,
                    provider: provider("block_state_provider")?,
                }
            }
            "attached_to_logs" => Self::AttachedToLogs {
                probability: probability()?,
                provider: provider("block_provider")?,
                directions: directions()?,
            },
            "attached_to_leaves" => {
                let number = |key: &str, least| int(&json[key], least, 16, key);
                Self::AttachedToLeaves {
                    probability: probability()?,
                    apart: [
                        number("exclusion_radius_xz", 0)?,
                        number("exclusion_radius_y", 0)?,
                    ],
                    room: number("required_empty_blocks", 1)?,
                    provider: provider("block_provider")?,
                    directions: directions()?,
                }
            }
            "shelf_mushroom" => Self::ShelfMushroom(probability()?),
            "creaking_heart" => Self::CreakingHeart {
                probability: probability()?,
                logs: predicate::tag("minecraft:block", "minecraft:logs")?,
            },
            "pale_moss" => Self::PaleMoss {
                leaves: chance("leaves_probability")?,
                trunk: chance("trunk_probability")?,
                ground: chance("ground_probability")?,
                patch: loader
                    .nested(&json!({"feature": "minecraft:pale_moss_patch", "placement": []}))?,
            },
            other => return invalid(format!("unknown tree decorator {other}")),
        }))
    }

    /// The most blocks it looks at, for a tree of at most so many logs and leaves.
    /// At least 1: each is walked at every placement, whatever there is to decorate.
    pub(super) fn cost(&self, logs: u64, leaves: u64) -> u64 {
        let looked = match self {
            Self::TrunkVine | Self::Cocoa(_) => logs.saturating_mul(4),
            Self::LeaveVine(_) => leaves.saturating_mul(4 * 6),
            // Four sides of each log, each with the mushrooms and the water around.
            Self::ShelfMushroom(_) => logs.saturating_mul(4 * 16),
            Self::Beehive(_) => logs.saturating_mul(2).saturating_add(leaves),
            // The six blocks around each log.
            Self::CreakingHeart { .. } => logs.saturating_mul(7),
            // The patch, and a hanger of a few blocks under a log or a leaf.
            Self::PaleMoss { patch, .. } => patch
                .work()
                .saturating_add((logs + leaves).saturating_mul(16)),
            // Nine circles of 21 columns of 6 blocks at most for each log of the base.
            Self::AlterGround(provider) => {
                let column = provider.cost().saturating_add(1);
                logs.saturating_mul(column.saturating_mul(9 * 21 * 6))
            }
            Self::PlaceOnGround {
                tries, provider, ..
            } => (*tries as u64).saturating_mul(provider.cost().saturating_add(2)),
            Self::AttachedToLogs { provider, .. } => {
                logs.saturating_mul(provider.cost().saturating_add(1))
            }
            Self::AttachedToLeaves {
                apart,
                room,
                provider,
                ..
            } => {
                let near = (2 * apart[0] + 1).pow(2) as u64;
                leaves.saturating_mul(provider.cost().saturating_add(*room as u64 + near))
            }
        };
        looked.max(1)
    }

    /// The patch it places, and itself.
    pub(super) fn depth(&self) -> u32 {
        match self {
            Self::PaleMoss { patch, .. } => patch.depth() + 1,
            _ => 0,
        }
    }

    pub(super) fn place(&self, context: &mut Context<'_, '_>, random: &mut impl RandomSource) {
        match self {
            Self::TrunkVine => trunk_vine(context, random),
            &Self::LeaveVine(probability) => leave_vine(context, random, probability),
            &Self::Cocoa(probability) => cocoa(context, random, probability),
            &Self::Beehive(probability) => beehive(context, random, probability),
            &Self::ShelfMushroom(probability) => shelf_mushroom(context, random, probability),
            &Self::CreakingHeart { probability, logs } => {
                creaking_heart(context, random, probability, logs);
            }
            Self::PaleMoss {
                leaves,
                trunk,
                ground,
                patch,
            } => pale_moss(context, random, [*leaves, *trunk, *ground], patch),
            Self::AlterGround(provider) => alter_ground(context, random, provider),
            &Self::PlaceOnGround {
                tries,
                radius,
                height,
                ref provider,
            } => place_on_ground(context, random, tries, [radius, height], provider),
            Self::AttachedToLogs {
                probability,
                provider,
                directions,
            } => {
                for log in shuffled(&context.logs, random) {
                    let pos = offset_by(log, pick(directions, random));
                    if random.next_float() <= *probability && context.air(pos) {
                        let state = provider.state(context.region, random, pos);
                        context.set(pos, state);
                    }
                }
            }
            &Self::AttachedToLeaves {
                probability,
                apart,
                room,
                ref provider,
                ref directions,
            } => {
                // As (x, z, y), to search a column at once.
                let mut placed = BTreeSet::new();
                for leaf in shuffled(&context.leaves, random) {
                    let step = pick(directions, random);
                    let pos = offset_by(leaf, step);
                    let free = |i| context.air(offset_by(leaf, step.map(|s| s * i)));
                    if !near(&placed, pos, apart)
                        && random.next_float() < probability
                        && (1..=room).all(free)
                    {
                        placed.insert([pos[0], pos[2], pos[1]]);
                        let state = provider.state(context.region, random, pos);
                        context.set(pos, state);
                    }
                }
            }
        }
    }
}

/// `CreakingHeartDecorator`: one log hidden among logs on all six sides becomes a heart.
fn creaking_heart(
    context: &mut Context<'_, '_>,
    random: &mut impl RandomSource,
    probability: f32,
    logs: &[u16],
) {
    if context.logs.is_empty() || random.next_float() >= probability {
        return;
    }
    let hidden = shuffled(&context.logs, random).into_iter().find(|&pos| {
        STEPS
            .iter()
            .all(|&(_, step)| in_block_tag(logs, context.region.block(offset_by(pos, step))))
    });
    let heart = Block::CREAKING_HEART
        .default_state()
        .with_property("creaking_heart_state", "dormant")
        .and_then(|heart| heart.with_property("natural", "true"));
    if let (Some(pos), Some(heart)) = (hidden, heart) {
        context.set(pos, heart);
    }
}

/// `PaleMossDecorator`: moss on the ground at the foot of the tree, and hanging from its
/// logs and leaves.
fn pale_moss(
    context: &mut Context<'_, '_>,
    random: &mut impl RandomSource,
    [leaves, trunk, ground]: [f32; 3],
    patch: &Nested,
) {
    // The lowest log, the first of them in a shuffled order.
    let lowest = shuffled(&context.logs, random)
        .into_iter()
        .min_by_key(|pos| pos[1]);
    let Some(foot) = lowest else {
        return;
    };
    if random.next_float() < ground {
        patch.place(context.region, random, offset_by(foot, [0, 1, 0]));
    }
    for (list, chance) in [
        (context.logs.clone(), trunk),
        (context.leaves.clone(), leaves),
    ] {
        for pos in list {
            if random.next_float() < chance {
                let below = offset_by(pos, [0, -1, 0]);
                if context.air(below) {
                    moss_hanger(context, random, below);
                }
            }
        }
    }
}

/// A string of hanging moss from `pos` down, ending at random or over what is not air.
fn moss_hanger(context: &mut Context<'_, '_>, random: &mut impl RandomSource, mut pos: [i32; 3]) {
    let moss = Block::PALE_HANGING_MOSS.default_state();
    let part = |tip: &str| moss.with_property("tip", tip).unwrap_or(moss);
    // Below the world all is air: bounded by more than its height.
    for _ in 0..4096 {
        let below = offset_by(pos, [0, -1, 0]);
        if !context.air(below) || random.next_float() < 0.5 {
            break;
        }
        context.set(pos, part("false"));
        pos = below;
    }
    context.set(pos, part("true"));
}

/// `Util.shuffle`.
fn shuffle(list: &mut [[i32; 3]], random: &mut impl RandomSource) {
    for i in (2..=list.len()).rev() {
        let other = random.next_int_bounded(i32::try_from(i).unwrap_or(i32::MAX)) as usize;
        list.swap(i - 1, other);
    }
}

fn shuffled(list: &[[i32; 3]], random: &mut impl RandomSource) -> Vec<[i32; 3]> {
    let mut list = list.to_vec();
    shuffle(&mut list, random);
    list
}

/// `Util.getRandom`, which draws even from a list of one.
fn pick(directions: &[[i32; 3]], random: &mut impl RandomSource) -> [i32; 3] {
    directions[random.next_int_bounded(directions.len() as i32) as usize]
}

/// Whether one of `placed`, as (x, z, y), is within `apart` of `pos`.
fn near(placed: &BTreeSet<[i32; 3]>, [x, y, z]: [i32; 3], [across, up]: [i32; 2]) -> bool {
    let column = |dx: i32, dz: i32| {
        let [x, z] = [x.wrapping_add(dx), z.wrapping_add(dz)];
        let rows = [x, z, y.saturating_sub(up)]..=[x, z, y.saturating_add(up)];
        placed.range(rows).next().is_some()
    };
    (-across..=across).any(|dx| (-across..=across).any(|dz| column(dx, dz)))
}

/// `ShelfMushroomDecorator`: on two sides of a standing trunk, near its foot, or along
/// both sides of a fallen log.
fn shelf_mushroom(context: &mut Context<'_, '_>, random: &mut impl RandomSource, probability: f32) {
    if random.next_float() >= probability {
        return;
    }
    let (Some(&first), Some(&last)) = (context.logs.first(), context.logs.last()) else {
        return;
    };
    let fallen = first[1] == last[1];
    let sides = if !fallen {
        let side = random.next_int_bounded(4) as usize;
        [side, (side + 1) % 4]
    } else if first[0] != last[0] {
        [0, 2]
    } else {
        [1, 3]
    };
    for i in 0..context.logs.len() {
        let log = context.logs[i];
        if !fallen && !(1..=4).contains(&(log[1] - first[1])) {
            continue;
        }
        for side in sides {
            if random.next_float() > 0.25 {
                continue;
            }
            let (step, facing) = SIDES[side];
            if !place_shelf_mushroom(context, random, log, offset_by(log, step), facing, fallen) {
                continue;
            }
            // A standing trunk takes one at each height.
            if !fallen {
                break;
            }
        }
    }
}

/// One mushroom at `pos`, turned away from `log`: not by water, and on a standing trunk
/// not over another, on a fallen log not beside one.
fn place_shelf_mushroom(
    context: &mut Context<'_, '_>,
    random: &mut impl RandomSource,
    log: [i32; 3],
    pos: [i32; 3],
    facing: &str,
    fallen: bool,
) -> bool {
    let is = |pos, block| context.region.block(pos).block() == block;
    let beside = |pos, block| {
        SIDES
            .iter()
            .any(|&(step, _)| is(offset_by(pos, step), block))
    };
    let wet = is(pos, Block::WATER) || beside(pos, Block::WATER);
    if !context.region.block(pos).replaceable() || wet {
        return false;
    }
    let taken = if fallen {
        beside(pos, Block::SHELF_MUSHROOM) || beside(log, Block::SHELF_MUSHROOM)
    } else {
        is(offset_by(pos, [0, -1, 0]), Block::SHELF_MUSHROOM)
    };
    if taken {
        return false;
    }
    let age = if random.next_int_bounded(2) == 0 {
        "0"
    } else {
        "1"
    };
    let state = Block::SHELF_MUSHROOM.default_state();
    let state = state
        .with_property("age", age)
        .and_then(|state| state.with_property("facing", facing));
    if let Some(state) = state {
        context.set(pos, state);
    }
    true
}

fn trunk_vine(context: &mut Context<'_, '_>, random: &mut impl RandomSource) {
    for i in 0..context.logs.len() {
        let log = context.logs[i];
        // The vine to the west hangs on its east side, and so on.
        for (step, face) in [(3, "east"), (1, "west"), (0, "south"), (2, "north")] {
            if random.next_int_bounded(3) > 0 {
                let pos = offset_by(log, SIDES[step].0);
                if context.air(pos) {
                    context.vine(pos, face);
                }
            }
        }
    }
}

fn leave_vine(context: &mut Context<'_, '_>, random: &mut impl RandomSource, probability: f32) {
    for i in 0..context.leaves.len() {
        let leaf = context.leaves[i];
        for (step, face) in [(3, "east"), (1, "west"), (0, "south"), (2, "north")] {
            if random.next_float() < probability {
                let mut pos = offset_by(leaf, SIDES[step].0);
                if context.air(pos) {
                    // It hangs down for up to four blocks more.
                    context.vine(pos, face);
                    for _ in 0..4 {
                        pos = offset_by(pos, [0, -1, 0]);
                        if !context.air(pos) {
                            break;
                        }
                        context.vine(pos, face);
                    }
                }
            }
        }
    }
}

fn cocoa(context: &mut Context<'_, '_>, random: &mut impl RandomSource, probability: f32) {
    if random.next_float() >= probability {
        return;
    }
    let Some(&[_, bottom, _]) = context.logs.first() else {
        return;
    };
    for i in 0..context.logs.len() {
        let log = context.logs[i];
        if log[1] - bottom > 2 {
            continue;
        }
        for (side, (_, facing)) in SIDES.iter().enumerate() {
            if random.next_float() <= 0.25 {
                // On the other side, turned back to the log.
                let pos = offset_by(log, SIDES[(side + 2) % 4].0);
                if context.air(pos) {
                    let age = ["0", "1", "2"][random.next_int_bounded(3) as usize];
                    let cocoa = Block::COCOA.default_state().with_property("age", age);
                    if let Some(cocoa) = cocoa.and_then(|c| c.with_property("facing", facing)) {
                        context.set(pos, cocoa);
                    }
                }
            }
        }
    }
}

fn beehive(context: &mut Context<'_, '_>, random: &mut impl RandomSource, probability: f32) {
    let (Some(&first), Some(&last)) = (context.logs.first(), context.logs.last()) else {
        return;
    };
    if random.next_float() >= probability {
        return;
    }
    let y = match context.leaves.first() {
        Some(leaf) => (leaf[1] - 1).max(first[1] + 1),
        None => (first[1] + 1 + random.next_int_bounded(3)).min(last[1]),
    };
    // Every side but the one behind a nest, which faces south.
    let mut places: Vec<_> = (context.logs.iter().filter(|log| log[1] == y))
        .flat_map(|&log| [1, 2, 3].map(|side| offset_by(log, SIDES[side].0)))
        .collect();
    shuffle(&mut places, random);
    let free = |&pos: &[i32; 3]| context.air(pos) && context.air(offset_by(pos, [0, 0, 1]));
    let Some(pos) = places.into_iter().find(free) else {
        return;
    };
    let nest = Block::BEE_NEST
        .default_state()
        .with_property("facing", "south");
    if let Some(nest) = nest
        && context.set(pos, nest)
    {
        let count = 2 + random.next_int_bounded(2);
        let bees = (0..count).map(|_| random.next_int_bounded(599)).collect();
        context.region.set_bees(pos, bees);
    }
}

fn alter_ground(
    context: &mut Context<'_, '_>,
    random: &mut impl RandomSource,
    provider: &StateProvider,
) {
    for log in context.base() {
        for corner in [[-1, 0, -1], [2, 0, -1], [-1, 0, 2], [2, 0, 2]] {
            circle(context, random, provider, offset_by(log, corner));
        }
        for _ in 0..5 {
            let place = random.next_int_bounded(64);
            let [x, z] = [place % 8, place / 8];
            if x == 0 || x == 7 || z == 0 || z == 7 {
                circle(context, random, provider, offset_by(log, [x - 3, 0, z - 3]));
            }
        }
    }
}

/// A square of five by five without its corners, each column altered once.
fn circle(
    context: &mut Context<'_, '_>,
    random: &mut impl RandomSource,
    provider: &StateProvider,
    center: [i32; 3],
) {
    for x in -2..=2_i32 {
        for z in -2..=2_i32 {
            if x.abs() == 2 && z.abs() == 2 {
                continue;
            }
            for up in (-3..=2).rev() {
                let pos = offset_by(center, [x, up, z]);
                if let Some(state) = provider.optional(context.region, random, pos) {
                    context.set(pos, state);
                    break;
                }
                if up < 0 && !context.air(pos) {
                    break;
                }
            }
        }
    }
}

fn place_on_ground(
    context: &mut Context<'_, '_>,
    random: &mut impl RandomSource,
    tries: i32,
    [radius, height]: [i32; 2],
    provider: &StateProvider,
) {
    let base = context.base();
    let Some(&first) = base.first() else {
        return;
    };
    let (mut least, mut most) = (first, first);
    for pos in base {
        for axis in [0, 2] {
            least[axis] = least[axis].min(pos[axis]);
            most[axis] = most[axis].max(pos[axis]);
        }
    }
    let least = offset_by(least, [-radius, -height, -radius]);
    let most = offset_by(most, [radius, height, radius]);
    for _ in 0..tries {
        let pos = std::array::from_fn(|a| {
            least[a].wrapping_add(random.next_int_bounded(most[a].wrapping_sub(least[a]) + 1))
        });
        let above = offset_by(pos, [0, 1, 0]);
        let there = context.region.block(above);
        if (there.air() || there.block() == Block::VINE)
            && context.region.block(pos).solid_render()
            && context
                .region
                .height(Heightmap::MotionBlockingNoLeaves, pos[0], pos[2])
                <= above[1]
        {
            let state = provider.state(context.region, random, above);
            context.set(above, state);
        }
    }
}
