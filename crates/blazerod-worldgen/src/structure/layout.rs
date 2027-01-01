//! The pieces of a jigsaw structure from its start (`JigsawPlacement`): which element of
//! which pool is joined to which jigsaw, turned how, and where. No block is written.
//! Those made lately are kept in [`store::Layouts`].

pub mod store;

use std::collections::{BTreeMap, VecDeque};

use blazerod_data::BlockState;

use super::{
    piece::BoundingBox,
    pool::{Element, Pool, Pools, Projection, turned_place},
    template::Rotation,
};
use crate::random::RandomSource;

/// The most pieces of a layout, and the most turns of an element it tries: a pack could
/// otherwise make it fill its box block by block. A village of vanilla's
/// stays far below; of size 20 and 128 blocks, the most a structure may ask, one has
/// under 3,000 pieces.
pub const MAX_PIECES: usize = 8192;
pub const MAX_TRIES: u32 = 4_000_000;

const LIMITS: Limits = Limits {
    pieces: MAX_PIECES,
    tries: MAX_TRIES,
};

#[derive(Clone, Copy, Debug)]
struct Limits {
    pieces: usize,
    tries: u32,
}

const ROTATIONS: [Rotation; 4] = [
    Rotation::None,
    Rotation::Quarter,
    Rotation::Half,
    Rotation::ThreeQuarters,
];

/// The fields of a jigsaw structure which its layout depends on.
#[derive(Clone, Debug)]
pub struct Config {
    pub start_pool: usize,
    /// The jigsaw of the first piece put at the start, rather than its corner.
    pub start_jigsaw: Option<String>,
    /// `size`: how many times pieces are joined one to another.
    pub depth: u32,
    pub expansion_hack: bool,
    /// Whether the first piece is put on the ground.
    pub on_ground: bool,
    /// `max_distance_from_center`, along `x` and `z` then `y`.
    pub horizontal: i32,
    pub vertical: i32,
    /// `dimension_padding`: blocks kept free at the bottom and top of the world.
    pub padding: [i32; 2],
    /// Each name which stands for another pool for this start, and that pool.
    pub aliases: Vec<(String, String)>,
}

/// The pool which `name` stands for among `aliases`, itself if it is no alias.
#[must_use]
pub fn aliased<'a>(aliases: &'a [(String, String)], name: &'a str) -> &'a str {
    let found = aliases.iter().find(|one| one.0 == name);
    found.map_or(name, |one| one.1.as_str())
}

/// Where a piece was joined to another, and what the ground does there
/// (`JigsawJunction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Junction {
    pub source: [i32; 3],
    pub delta_y: i32,
    pub projection: Projection,
}

#[derive(Clone, Debug)]
pub struct Placed {
    pub pool: usize,
    /// In [`Pool::elements`].
    pub element: u16,
    /// Where the corner of its template is.
    pub position: [i32; 3],
    pub rotation: Rotation,
    pub bounds: BoundingBox,
    /// How far above its lowest blocks the ground is.
    pub ground_delta: i32,
    pub junctions: Vec<Junction>,
}

/// What a layout cost: the columns whose height it asked, and the turns of elements it
/// tried.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub heights: u32,
    pub tries: u32,
}

#[derive(Debug)]
pub struct Layout {
    pub pieces: Vec<Placed>,
    /// Where the biome of the structure is asked (`GenerationStub.position`).
    pub center: [i32; 3],
    pub cost: Cost,
}

/// A jigsaw block of an element, turned and placed.
#[derive(Clone, Copy, Debug)]
struct Joint {
    pos: [i32; 3],
    front: &'static str,
    top: &'static str,
    rollable: bool,
    /// None for the jigsaw a feature stands for, which anything may be joined to.
    name: Option<&'static str>,
    target: &'static str,
    pool: &'static str,
    placement_priority: i32,
    selection_priority: i32,
}

impl Joint {
    /// The block it looks at.
    fn faced(&self) -> [i32; 3] {
        let [x, y, z] = self.pos;
        match self.front {
            "down" => [x, y - 1, z],
            "up" => [x, y + 1, z],
            "north" => [x, y, z - 1],
            "south" => [x, y, z + 1],
            "west" => [x - 1, y, z],
            _ => [x + 1, y, z],
        }
    }

    fn rise(&self) -> i32 {
        self.faced()[1] - self.pos[1]
    }

    /// `JigsawBlock.canAttach`.
    fn takes(&self, other: &Self) -> bool {
        let opposite = match self.front {
            "down" => "up",
            "up" => "down",
            "north" => "south",
            "south" => "north",
            "west" => "east",
            _ => "west",
        };
        other.front == opposite
            && (self.rollable || self.top == other.top)
            && other.name.is_none_or(|name| name == self.target)
    }
}

/// Whether room is made above a piece `tall` blocks high for those joined within it.
fn makes_room(config: &Config, tall: i32) -> bool {
    config.expansion_hack && tall <= 16
}

/// `Util.shuffle`.
fn shuffle<T>(list: &mut [T], random: &mut impl RandomSource) {
    for size in (2..=list.len()).rev() {
        let with = random.next_int_bounded(i32::try_from(size).unwrap_or(i32::MAX));
        list.swap(size - 1, with as usize);
    }
}

/// The jigsaws of an element with its corner at `position`, shuffled, those of the
/// highest selection priority first (`getShuffledJigsawBlocks`).
fn joints(
    element: &Element,
    position: [i32; 3],
    rotation: Rotation,
    random: &mut impl RandomSource,
) -> Vec<Joint> {
    let piece = match element {
        Element::Empty => return Vec::new(),
        Element::Feature { .. } => {
            return vec![Joint {
                pos: position,
                front: "down",
                top: "south",
                rollable: true,
                name: None,
                target: "minecraft:empty",
                pool: "minecraft:empty",
                placement_priority: 0,
                selection_priority: 0,
            }];
        }
        Element::Template(_) | Element::List(_) => match element.templates().first() {
            Some(piece) => piece,
            None => return Vec::new(),
        },
    };
    let template = piece.template;
    let palette = template.palettes.first();
    let joint = |jigsaw: &'static blazerod_data::Jigsaw| {
        let ids = palette?.get(usize::from(jigsaw.state))?;
        let state = BlockState::from_id(ids[rotation as usize])?;
        let orientation = state.properties().find(|p| p.0 == "orientation")?.1;
        let (front, top) = orientation.split_once('_')?;
        let [x, y, z] = turned_place(jigsaw.at.map(i32::from), rotation);
        Some(Joint {
            pos: [position[0] + x, position[1] + y, position[2] + z],
            front,
            top,
            rollable: jigsaw.rollable,
            name: Some(jigsaw.name),
            target: jigsaw.target,
            pool: jigsaw.pool,
            placement_priority: jigsaw.placement_priority,
            selection_priority: jigsaw.selection_priority,
        })
    };
    let mut joints: Vec<Joint> = template.jigsaws.iter().filter_map(joint).collect();
    shuffle(&mut joints, random);
    by_priority(&mut joints);
    joints
}

/// The higher selection priority first, keeping the order within one.
fn by_priority(joints: &mut [Joint]) {
    joints.sort_by_key(|joint| std::cmp::Reverse(joint.selection_priority));
}

/// The blocks an element covers with its corner at `position`.
fn bounds(element: &Element, position: [i32; 3], rotation: Rotation) -> BoundingBox {
    // The most of its templates along each side: they share their corner.
    let size = element.templates().iter().fold([1; 3], |size, piece| {
        std::array::from_fn(|a| size[a].max(i32::from(piece.template.size[a])))
    });
    let last = turned_place(size.map(|size| size - 1), rotation);
    BoundingBox {
        min: std::array::from_fn(|a| position[a] + last[a].min(0)),
        max: std::array::from_fn(|a| position[a] + last[a].max(0)),
    }
}

/// Where pieces may still go: within a box, and in none of those taken.
#[derive(Debug)]
struct Free {
    within: BoundingBox,
    taken: Vec<BoundingBox>,
}

impl Free {
    fn fits(&self, bounds: &BoundingBox) -> bool {
        self.within.contains(bounds.min)
            && self.within.contains(bounds.max)
            && !self.taken.iter().any(|taken| taken.intersects(bounds))
    }
}

/// `SequencedPriorityIterator`: the highest priority first, and in the order added
/// within one.
#[derive(Debug, Default)]
struct Queue {
    queues: BTreeMap<i32, VecDeque<(usize, usize, u32)>>,
    highest: Option<i32>,
}

impl Queue {
    fn add(&mut self, entry: (usize, usize, u32), priority: i32) {
        self.queues.entry(priority).or_default().push_back(entry);
        if self.highest.is_none_or(|highest| priority >= highest) {
            self.highest = Some(priority);
        }
    }

    fn pop(&mut self) -> Option<(usize, usize, u32)> {
        let highest = self.highest?;
        let queue = self.queues.get_mut(&highest)?;
        let entry = queue.pop_front()?;
        if queue.is_empty() {
            // As vanilla, which never goes back to the smallest of all priorities.
            let mut rest = self.queues.iter().rev();
            let next = rest.find(|(priority, queue)| **priority > i32::MIN && !queue.is_empty());
            self.highest = next.map(|(&priority, _)| priority);
        }
        Some(entry)
    }
}

struct Assembly<'a, R, H> {
    pools: &'a Pools,
    config: &'a Config,
    random: &'a mut R,
    /// The height of the first free block of a column (`WORLD_SURFACE_WG`).
    height: H,
    pieces: Vec<Placed>,
    free: Vec<Free>,
    queue: Queue,
    cost: Cost,
    limits: Limits,
}

/// The layout of a structure whose start is at `position`, in a world whose lowest and
/// highest blocks are `world`, drawing from `random`; none where nothing starts, or
/// where `accept` refuses the middle of the first piece: the others are then not joined.
pub fn assemble<R: RandomSource>(
    pools: &Pools,
    config: &Config,
    position: [i32; 3],
    world: [i32; 2],
    random: &mut R,
    height: impl FnMut(i32, i32) -> i32,
    accept: impl FnOnce([i32; 3]) -> bool,
) -> Option<Layout> {
    assemble_within(
        LIMITS, pools, config, position, world, random, height, accept,
    )
}

#[allow(clippy::too_many_arguments)]
fn assemble_within<R: RandomSource>(
    limits: Limits,
    pools: &Pools,
    config: &Config,
    position: [i32; 3],
    world: [i32; 2],
    random: &mut R,
    height: impl FnMut(i32, i32) -> i32,
    accept: impl FnOnce([i32; 3]) -> bool,
) -> Option<Layout> {
    let mut assembly = Assembly {
        pools,
        config,
        random,
        height,
        pieces: Vec::new(),
        free: Vec::new(),
        queue: Queue::default(),
        cost: Cost::default(),
        limits,
    };
    let center = assembly.start(position, world, accept)?;
    Some(Layout {
        pieces: assembly.pieces,
        center,
        cost: assembly.cost,
    })
}

impl<R: RandomSource, H: FnMut(i32, i32) -> i32> Assembly<'_, R, H> {
    fn surface(&mut self, x: i32, z: i32) -> i32 {
        self.cost.heights += 1;
        (self.height)(x, z)
    }

    /// The first piece, then all which are joined to it.
    fn start(
        &mut self,
        position: [i32; 3],
        world: [i32; 2],
        accept: impl FnOnce([i32; 3]) -> bool,
    ) -> Option<[i32; 3]> {
        let pools = self.pools;
        let config = self.config;
        let rotation = ROTATIONS[self.random.next_int_bounded(4) as usize];
        let pool = pools.pool(config.start_pool);
        let drawn = i32::try_from(pool.weighted.len()).ok().filter(|&n| n > 0)?;
        let drawn = self.random.next_int_bounded(drawn) as usize;
        let index = pool.weighted[drawn];
        let element = &pool.elements[usize::from(index)];
        if matches!(element, Element::Empty) {
            return None;
        }
        let anchor = match &config.start_jigsaw {
            None => position,
            Some(wanted) => {
                let joints = joints(element, position, rotation, self.random);
                let found = joints.into_iter().find(|j| j.name == Some(wanted.as_str()));
                found?.pos
            }
        };
        let local: [i32; 3] = std::array::from_fn(|a| anchor[a] - position[a]);
        let mut corner: [i32; 3] = std::array::from_fn(|a| position[a] - local[a]);
        let mut box_ = bounds(element, corner, rotation);
        let x = (box_.max[0] + box_.min[0]) / 2;
        let z = (box_.max[2] + box_.min[2]) / 2;
        let bottom = if config.on_ground {
            position[1] + self.surface(x, z)
        } else {
            corner[1]
        };
        // `getGroundLevelDelta`, 1 for every element.
        let rise = bottom - (box_.min[1] + 1);
        corner[1] += rise;
        box_.min[1] += rise;
        box_.max[1] += rise;
        let [low, high] = config.padding;
        if config.padding != [0, 0]
            && (box_.min[1] < world[0] + low || box_.max[1] > world[1] - high)
        {
            return None;
        }
        let y = bottom + local[1];
        if !accept([x, y, z]) {
            return None;
        }
        self.pieces.push(Placed {
            pool: config.start_pool,
            element: index,
            position: corner,
            rotation,
            bounds: box_,
            ground_delta: 1,
            junctions: Vec::new(),
        });
        if config.depth > 0 {
            let within = BoundingBox {
                min: [
                    x - config.horizontal,
                    (y - config.vertical).max(world[0] + low),
                    z - config.horizontal,
                ],
                max: [
                    x + config.horizontal,
                    (y + config.vertical).min(world[1] - high),
                    z + config.horizontal,
                ],
            };
            self.free.push(Free {
                within,
                taken: vec![box_],
            });
            self.join(0, 0, 0);
            while let Some((piece, free, depth)) = self.queue.pop() {
                self.join(piece, free, depth);
            }
        } else {
            // Vanilla hands over the pieces only when it may join some: of size 0, none.
            self.pieces.clear();
        }
        Some([x, y, z])
    }

    /// The tallest a piece joined within `box_` to one of `joints` may be, when pieces
    /// are made room for.
    fn expansion(&self, joints: &[Joint], box_: &BoundingBox) -> i32 {
        let pools = self.pools;
        let height = |joint: &Joint| {
            if !box_.contains(joint.faced()) {
                return 0;
            }
            let name = aliased(&self.config.aliases, joint.pool);
            let pool = pools.get(name).map(|(_, pool)| pool);
            let fallback = pool.map(|pool| pools.pool(pool.fallback).max_height);
            let own = pool.map(|pool| pool.max_height);
            own.unwrap_or(0).max(fallback.unwrap_or(0))
        };
        joints.iter().map(height).max().unwrap_or(0)
    }

    /// Joins a piece to each jigsaw of the piece `source` which takes one
    /// (`tryPlacingChildren`). `context` is where those outside of it may go.
    fn join(&mut self, source: usize, context: usize, depth: u32) {
        let pools = self.pools;
        let from = &self.pieces[source];
        let (from_bounds, from_delta) = (from.bounds, from.ground_delta);
        let (position, rotation) = (from.position, from.rotation);
        let element = &pools.pool(from.pool).elements[usize::from(from.element)];
        let from_projection = projection(element);
        let mut inside = None;
        for joint in joints(element, position, rotation, self.random) {
            let name = aliased(&self.config.aliases, joint.pool);
            let Some((target_index, target)) = pools.get(name) else {
                continue;
            };
            // Vanilla knows the empty pool by its name.
            let usable = |pool: &Pool| !pool.weighted.is_empty() || pool.name == "minecraft:empty";
            let fallback_index = target.fallback;
            let fallback = pools.pool(fallback_index);
            if !usable(target) || !usable(fallback) {
                continue;
            }
            let faced = joint.faced();
            let local_y = joint.pos[1] - from_bounds.min[1];
            let free = if from_bounds.contains(faced) {
                *inside.get_or_insert_with(|| {
                    self.free.push(Free {
                        within: from_bounds,
                        taken: Vec::new(),
                    });
                    self.free.len() - 1
                })
            } else {
                context
            };
            let mut candidates: Vec<(usize, u16)> = Vec::new();
            for (at, pool, drawn) in [
                (target_index, target, depth != self.config.depth),
                (fallback_index, fallback, true),
            ] {
                if drawn {
                    let mut shuffled = pool.weighted.clone();
                    shuffle(&mut shuffled, self.random);
                    candidates.extend(shuffled.into_iter().map(|element| (at, element)));
                }
            }
            let mut base = None;
            'candidates: for (pool, index) in candidates {
                let element = &pools.pool(pool).elements[usize::from(index)];
                if matches!(element, Element::Empty) {
                    break;
                }
                let projection_of_target = projection(element);
                let rigid = projection_of_target == Projection::Rigid;
                let mut rotations = ROTATIONS;
                shuffle(&mut rotations, self.random);
                for turn in rotations {
                    if self.cost.tries >= self.limits.tries
                        || self.pieces.len() >= self.limits.pieces
                    {
                        return;
                    }
                    self.cost.tries += 1;
                    let others = joints(element, [0; 3], turn, self.random);
                    let box_ = bounds(element, [0; 3], turn);
                    let tall = box_.max[1] - box_.min[1] + 1;
                    let expand = if makes_room(self.config, tall) {
                        self.expansion(&others, &box_)
                    } else {
                        0
                    };
                    for other in others.iter().filter(|other| joint.takes(other)) {
                        let corner: [i32; 3] = std::array::from_fn(|a| faced[a] - other.pos[a]);
                        let mut placed = bounds(element, corner, turn);
                        let delta = local_y - other.pos[1] + joint.rise();
                        let y = if from_projection == Projection::Rigid && rigid {
                            from_bounds.min[1] + delta
                        } else {
                            let base = *base
                                .get_or_insert_with(|| self.surface(joint.pos[0], joint.pos[2]));
                            base - other.pos[1]
                        };
                        let shift = y - placed.min[1];
                        placed.min[1] += shift;
                        placed.max[1] += shift;
                        if expand > 0 {
                            let height = (expand + 1).max(placed.max[1] - placed.min[1]);
                            placed.max[1] = placed.max[1].max(placed.min[1] + height);
                        }
                        if !self.free[free].fits(&placed) {
                            continue;
                        }
                        self.free[free].taken.push(placed);
                        let ground_delta = if rigid { from_delta - delta } else { 1 };
                        let junction_y = if from_projection == Projection::Rigid {
                            from_bounds.min[1] + local_y
                        } else if rigid {
                            y + other.pos[1]
                        } else {
                            let base = *base
                                .get_or_insert_with(|| self.surface(joint.pos[0], joint.pos[2]));
                            base + delta / 2
                        };
                        self.pieces[source].junctions.push(Junction {
                            source: [faced[0], junction_y - local_y + from_delta, faced[2]],
                            delta_y: delta,
                            projection: projection_of_target,
                        });
                        let back = Junction {
                            source: [
                                joint.pos[0],
                                junction_y - other.pos[1] + ground_delta,
                                joint.pos[2],
                            ],
                            delta_y: -delta,
                            projection: from_projection,
                        };
                        self.pieces.push(Placed {
                            pool,
                            element: index,
                            position: [corner[0], corner[1] + shift, corner[2]],
                            rotation: turn,
                            bounds: placed,
                            ground_delta,
                            junctions: vec![back],
                        });
                        if depth < self.config.depth {
                            let entry = (self.pieces.len() - 1, free, depth + 1);
                            self.queue.add(entry, joint.placement_priority);
                        }
                        break 'candidates;
                    }
                }
            }
        }
    }
}

fn projection(element: &Element) -> Projection {
    match element {
        Element::Empty => Projection::TerrainMatching,
        Element::Template(piece) => piece.projection,
        Element::List(pieces) => pieces
            .first()
            .map_or(Projection::Rigid, |piece| piece.projection),
        Element::Feature { projection, .. } => *projection,
    }
}

#[cfg(test)]
mod tests;
