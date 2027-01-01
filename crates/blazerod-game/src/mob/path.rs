//! The way from a creature to a cell: `PathFinder` and `WalkNodeEvaluator`, for a walker which
//! is at most two cells high; a door which creatures open is a way only for one which does.

use std::collections::HashMap;
use std::sync::LazyLock;

use blazerod_data::{Block, BlockState, properties};

use super::tagged;
use crate::body::state_at;
use crate::collision::{BlockView, Bounds, Collider, Mover};

/// `requiredPathLength`: a way is never held shorter than this, whatever the follow range.
const LEAST_LENGTH: f64 = 16.0;
/// The nodes looked at for each block of follow range.
const NODES_PER_BLOCK: f64 = 16.0;
/// `getMobJumpHeight`: a step of 0.6 is below it.
const JUMP_HEIGHT: f64 = 1.125;

/// `PathType`, those which a cow tells apart, in vanilla's order: of two kinds which cost the
/// same, the later one stands for both cells of a body. What only differs by its name is
/// `Passable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Blocked,
    Open,
    Walkable,
    DropDown,
    PowderSnow,
    Fence,
    Lava,
    Water,
    WaterBorder,
    Rail,
    FireNear,
    Fire,
    DamagingNear,
    Damaging,
    Passable,
    Door,
    Leaves,
    Sticky,
    Cautious,
    /// Beside what a creature over one cell wide had better not brush against.
    BigCloseToDanger,
}

impl Kind {
    /// `getPathfindingMalus` of a cow (`Animal` keeps out of fire); negative: no way through.
    pub(crate) fn malus(self) -> f32 {
        match self {
            Self::Open | Self::Walkable | Self::DropDown | Self::Passable | Self::Cautious => 0.0,
            Self::Water | Self::WaterBorder | Self::DamagingNear | Self::Sticky => 8.0,
            Self::FireNear => 16.0,
            Self::BigCloseToDanger => 4.0,
            // A rail is only walked on by a creature which stands on one already: not handled.
            Self::Blocked | Self::PowderSnow | Self::Fence | Self::Lava | Self::Rail => -1.0,
            Self::Door | Self::Fire | Self::Damaging | Self::Leaves => -1.0,
        }
    }
}

/// `isBurningBlock`.
pub(super) fn burns(state: BlockState) -> bool {
    let block = state.block();
    tagged(block, "minecraft:fire")
        || matches!(
            block,
            Block::LAVA | Block::MAGMA_BLOCK | Block::LAVA_CAULDRON
        )
        || (tagged(block, "minecraft:campfires") && state.get(properties::LIT) == Some(true))
}

/// `getPathTypeFromState`, worked out once for every state: the tags are looked through by name.
fn of_state(state: BlockState) -> Kind {
    static KINDS: LazyLock<Vec<Kind>> = LazyLock::new(|| {
        let states = (0..=u16::MAX).map_while(BlockState::from_id);
        states.map(classify).collect()
    });
    KINDS[usize::from(state.id())]
}

fn classify(state: BlockState) -> Kind {
    let block = state.block();
    if state.air() {
        return Kind::Open;
    }
    // Most blocks in no such tag, in vanilla's order of the kinds.
    let by_tag = [
        ("minecraft:pathfinding/drop_down", Kind::DropDown),
        ("minecraft:pathfinding/powder_snow", Kind::PowderSnow),
        ("minecraft:pathfinding/rails", Kind::Rail),
        ("minecraft:pathfinding/damaging", Kind::Damaging),
        ("minecraft:pathfinding/leaves", Kind::Leaves),
        ("minecraft:pathfinding/sticky", Kind::Sticky),
        ("minecraft:pathfinding/avoid_in_air", Kind::Passable),
        ("minecraft:pathfinding/damage_cautious", Kind::Cautious),
    ];
    if let Some(&(_, kind)) = by_tag.iter().find(|(tag, _)| tagged(block, tag)) {
        return kind;
    }
    let fluid = state.fluid().name();
    if fluid.ends_with("lava") {
        return Kind::Lava;
    }
    if burns(state) {
        return Kind::Fire;
    }
    if tagged(block, "minecraft:doors") {
        let open = state.get(properties::OPEN) == Some(true);
        return if open { Kind::Passable } else { Kind::Door };
    }
    let closed_gate =
        tagged(block, "minecraft:fence_gates") && state.get(properties::OPEN) != Some(true);
    if closed_gate || tagged(block, "minecraft:fences") || tagged(block, "minecraft:walls") {
        Kind::Fence
    } else if !state.pathfindable_land() {
        Kind::Blocked
    } else if fluid.ends_with("water") {
        Kind::Water
    } else {
        Kind::Open
    }
}

/// `getPathTypeStatic`: what it is to stand in the cell `at`.
pub(crate) fn kind_at(world: &impl BlockView, at: [i32; 3]) -> Kind {
    let [x, y, z] = at;
    let kind = of_state(state_at(world, at));
    if kind != Kind::Open {
        return kind;
    }
    let below = state_at(world, [x, y - 1, z]);
    match of_state(below) {
        Kind::Open | Kind::Water | Kind::Lava | Kind::Walkable => Kind::Open,
        under @ (Kind::Fire | Kind::Damaging | Kind::Sticky | Kind::Cautious) => under,
        Kind::PowderSnow | Kind::DropDown => Kind::Passable,
        // `checkNeighbourBlocks`.
        _ => {
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if dx == 0 && dz == 0 {
                            continue;
                        }
                        match of_state(state_at(world, [x + dx, y + dy, z + dz])) {
                            Kind::Damaging => return Kind::DamagingNear,
                            Kind::Fire | Kind::Lava => return Kind::FireNear,
                            Kind::Water => return Kind::WaterBorder,
                            Kind::Cautious => return Kind::Cautious,
                            _ => {}
                        }
                    }
                }
            }
            Kind::Walkable
        }
    }
}

/// `NodeEvaluator.entityHeight`: the cells a body of this height takes.
fn cells_high(height: f64) -> i32 {
    (height + 1.0) as i32
}

/// `NodeEvaluator.entityWidth`: the cells a body of this half width takes each way. A node
/// is the lowest corner of that square.
pub(super) fn cells_wide(half: f64) -> i32 {
    (2.0 * half + 1.0) as i32
}

/// `getPathTypeOfMob`: the worst of the cells which a body of `size` takes.
pub(super) fn kind_for_body(
    world: &impl BlockView,
    at: [i32; 3],
    size: [f64; 2],
    doors: bool,
) -> Kind {
    let [half, height] = size;
    let wide = cells_wide(half);
    if wide > 1 {
        return kind_for_wide_body(world, at, wide, height);
    }
    // `WALKABLE_DOOR`, cell by cell: a shut door which it opens, if it opens any; not one
    // which only power opens. What closes the other cell still does.
    let kind_at = |at| match kind_at(world, at) {
        Kind::Door if doors && opened_by_mobs(state_at(world, at)) => Kind::Walkable,
        kind => kind,
    };
    let feet = kind_at(at);
    let rank = |kind: Kind| (kind.malus(), kind);
    // Each cell is asked once: a search does this for every node it looks at.
    let (mut alike, mut fence) = (true, feet == Kind::Fence);
    let mut closed = (feet.malus() < 0.0).then_some(feet);
    let mut worst = feet;
    for dy in 1..cells_high(height) {
        let kind = kind_at([at[0], at[1] + dy, at[2]]);
        alike &= kind == feet;
        fence |= kind == Kind::Fence;
        closed = closed.or((kind.malus() < 0.0).then_some(kind));
        if rank(kind) > rank(worst) {
            worst = kind;
        }
    }
    if alike {
        return feet;
    }
    if fence {
        return Kind::Fence;
    }
    // One cell with no way through closes the whole.
    if let Some(closed) = closed {
        return closed;
    }
    if feet == Kind::Open && worst.malus() == 0.0 {
        Kind::Open
    } else {
        worst
    }
}

/// [`kind_for_body`] of a body over one cell wide (`isLargeMob`).
fn kind_for_wide_body(world: &impl BlockView, at: [i32; 3], wide: i32, height: f64) -> Kind {
    let [x, y, z] = at;
    let high = cells_high(height);
    // Without an allocation: a search asks this of every cell it looks at.
    let cells = (0..wide)
        .flat_map(|dx| (0..high).flat_map(move |dy| (0..wide).map(move |dz| [dx, dy, dz])));
    let mut kinds = cells.map(|[dx, dy, dz]| kind_at(world, [x + dx, y + dy, z + dz]));
    let first = kinds.next().unwrap_or(Kind::Blocked);
    let (mut alike, mut fence) = (true, first == Kind::Fence);
    // The first closed kind in vanilla's order, and the dearest, the later one of two which
    // cost the same.
    let mut closed = (first.malus() < 0.0).then_some(first);
    let mut worst = first;
    for kind in kinds {
        alike &= kind == first;
        fence |= kind == Kind::Fence;
        if kind.malus() < 0.0 {
            closed = Some(closed.map_or(kind, |other| other.min(kind)));
        }
        if (kind.malus(), kind) > (worst.malus(), worst) {
            worst = kind;
        }
    }
    if alike {
        return first;
    }
    if fence {
        return Kind::Fence;
    }
    if let Some(closed) = closed {
        return closed;
    }
    let near = Kind::BigCloseToDanger;
    let cheaper = kind_at(world, at).malus() < worst.malus();
    if cheaper && near.malus() < worst.malus() {
        near
    } else {
        worst
    }
}

/// `getFloorLevel`: the height stood at in the cell `at`; a floater stands half way up water.
pub(crate) fn floor(world: &impl BlockView, [x, y, z]: [i32; 3]) -> f64 {
    if state_at(world, [x, y, z]).fluid().name().ends_with("water") {
        return f64::from(y) + 0.5;
    }
    ground(world, [x, y, z])
}

/// The top of the block below the cell `at`.
pub(crate) fn ground(world: &impl BlockView, [x, y, z]: [i32; 3]) -> f64 {
    let under = state_at(world, [x, y - 1, z]);
    let top = under.collision_shape().iter().map(|shape| shape[4]);
    f64::from(y - 1) + top.fold(0.0, f64::max)
}

fn water(state: BlockState) -> bool {
    state.fluid().name().ends_with("water")
}

/// `getStart`: the cell a way begins in, for a body of `size` whose feet are at `at`, on the
/// ground or `afloat` in water.
pub(crate) fn start(
    world: &impl BlockView,
    min_y: i32,
    size: [f64; 2],
    at: [f64; 3],
    on_ground: bool,
    afloat: bool,
) -> [i32; 3] {
    let [x, y, z] = at;
    let half = size[0];
    let [cx, mut cy, cz] = at.map(|v| v.floor() as i32);
    if afloat {
        while water(state_at(world, [cx, cy, cz])) {
            cy += 1;
        }
        cy -= 1;
    } else if on_ground {
        cy = (y + 0.5).floor() as i32;
    } else {
        // Down to the cell over the first block which closes the way.
        let mut under = (y + 1.0).floor() as i32;
        while under > min_y {
            cy = under;
            under -= 1;
            let state = state_at(world, [cx, under, cz]);
            if !state.air() && !state.pathfindable_land() {
                break;
            }
        }
    }
    // Over an edge, a corner of the box may stand where its middle does not.
    let may = |[x, z]: [f64; 2]| {
        let cell = [x.floor() as i32, cy, z.floor() as i32];
        let kind = kind_for_body(world, cell, size, false);
        (kind != Kind::Open && kind.malus() >= 0.0).then_some(cell)
    };
    [
        [x, z],
        [x - half, z - half],
        [x - half, z + half],
        [x + half, z - half],
        [x + half, z + half],
    ]
    .into_iter()
    .find_map(may)
    .unwrap_or([cx, cy, cz])
}

#[derive(Debug, Clone, Copy)]
struct Node {
    at: [i32; 3],
    kind: Kind,
    malus: f32,
    cost: f32,
    total: f32,
    walked: f32,
    from: Option<usize>,
    /// Its place in the open set.
    place: Option<usize>,
    closed: bool,
}

/// `BinaryHeap`, as vanilla breaks its ties: of two ways as short, the same one is taken.
#[derive(Default)]
struct Open(Vec<usize>);

impl Open {
    fn put(&mut self, nodes: &mut [Node], place: usize, node: usize) {
        self.0[place] = node;
        nodes[node].place = Some(place);
    }

    fn rise(&mut self, nodes: &mut [Node], mut place: usize) {
        let node = self.0[place];
        while place > 0 {
            let above = (place - 1) / 2;
            let parent = self.0[above];
            if nodes[node].total >= nodes[parent].total {
                break;
            }
            self.put(nodes, place, parent);
            place = above;
        }
        self.put(nodes, place, node);
    }

    fn sink(&mut self, nodes: &mut [Node], mut place: usize) {
        let node = self.0[place];
        loop {
            let left = 2 * place + 1;
            if left >= self.0.len() {
                break;
            }
            let right = left + 1;
            let lower = match self.0.get(right) {
                Some(&other) if nodes[other].total <= nodes[self.0[left]].total => right,
                _ => left,
            };
            let child = self.0[lower];
            if nodes[child].total >= nodes[node].total {
                break;
            }
            self.put(nodes, place, child);
            place = lower;
        }
        self.put(nodes, place, node);
    }

    fn push(&mut self, nodes: &mut [Node], node: usize) {
        self.0.push(node);
        self.rise(nodes, self.0.len() - 1);
    }

    fn pop(&mut self, nodes: &mut [Node]) -> Option<usize> {
        let first = *self.0.first()?;
        let last = self.0.pop()?;
        if !self.0.is_empty() {
            self.0[0] = last;
            self.sink(nodes, 0);
        }
        nodes[first].place = None;
        Some(first)
    }
}

fn distance(a: [i32; 3], b: [i32; 3]) -> f32 {
    let square: f32 = (0..3).map(|i| ((b[i] - a[i]) as f32).powi(2)).sum();
    square.sqrt()
}

/// How a walker goes about a way.
#[derive(Clone, Copy)]
pub(crate) struct Gait {
    /// Its follow range as it is now: how long the way may be, and how much is looked at.
    pub(crate) range: f64,
    /// `getMaxFallDistance`: how many blocks it lets itself drop.
    pub(crate) drop: i32,
    /// Whether it swims (`canFloat`): one which does not goes along the bottom.
    pub(crate) floats: bool,
    /// Whether it opens doors (`canOpenDoors`).
    pub(crate) doors: bool,
    /// Whether its ways lead through water, up and down in it (`AmphibiousNodeEvaluator`).
    pub(crate) amphibious: bool,
    /// Whether it walks on lava, and fears water instead (the maluses of `Strider`).
    pub(crate) lava: bool,
    /// Whether no way of its leads through water (an enderman's malus).
    pub(crate) dry: bool,
}

impl Gait {
    /// `getPathfindingMalus` of the walker.
    pub(crate) fn malus(self, kind: Kind) -> f32 {
        match kind {
            Kind::Lava | Kind::Fire | Kind::FireNear if self.lava => 0.0,
            Kind::Water | Kind::WaterBorder if self.lava => -1.0,
            Kind::Water if self.dry => -1.0,
            _ => kind.malus(),
        }
    }
}

struct Search<'a, V: BlockView> {
    world: &'a V,
    collider: &'a mut Collider,
    min_y: i32,
    /// Half the width and the height of the walker.
    size: [f64; 2],
    gait: Gait,
    nodes: Vec<Node>,
    found: HashMap<[i32; 3], usize>,
    kinds: HashMap<[i32; 3], Kind>,
}

/// Where a step towards a cell ends, and how high.
#[derive(Clone, Copy)]
enum Landing {
    /// A node which can be walked to.
    Onto(usize),
    /// A drop too deep, or into something which closes the way: nothing to walk to, but a
    /// corner can be cut past it when it is lower.
    Gap([i32; 3]),
    /// A fence or a closed door: it stays in the way at its height.
    Post(i32),
    No,
}

/// What every step out of one node shares.
#[derive(Clone, Copy)]
struct Stride {
    /// The floor which the walker leaves.
    floor: f64,
    /// How many blocks it can still climb.
    climbs: u8,
    /// The direction it goes in; of a diagonal, the first of its two.
    way: [i32; 2],
}

impl<V: BlockView> Search<'_, V> {
    fn kind(&mut self, at: [i32; 3]) -> Kind {
        let (world, size, doors) = (self.world, self.size, self.gait.doors);
        let amphibious = self.gait.amphibious;
        let kinds = self.kinds.entry(at);
        *kinds.or_insert_with(|| {
            let kind = kind_for_body(world, at, size, doors);
            // Water beside what closes the way is a border.
            let [x, y, z] = at;
            let beside = [
                [1, 0, 0],
                [-1, 0, 0],
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, 1],
                [0, 0, -1],
            ];
            let walled = || {
                beside.iter().any(|[dx, dy, dz]| {
                    of_state(state_at(world, [x + dx, y + dy, z + dz])) == Kind::Blocked
                })
            };
            match kind {
                Kind::Water if amphibious && walled() => Kind::WaterBorder,
                _ => kind,
            }
        })
    }

    /// Whether the node is at a shut door on its way: no corner is cut by one, though one is
    /// by an open door.
    fn doorway(&self, landing: Landing) -> bool {
        let Landing::Onto(node) = landing else {
            return false;
        };
        let [x, y, z] = self.nodes[node].at;
        let shut = |at| {
            let state = state_at(self.world, at);
            opened_by_mobs(state) && state.get(properties::OPEN) != Some(true)
        };
        self.gait.doors && (shut([x, y, z]) || shut([x, y + 1, z]))
    }

    fn node(&mut self, at: [i32; 3], kind: Kind) -> usize {
        let nodes = &mut self.nodes;
        let index = *self.found.entry(at).or_insert_with(|| {
            nodes.push(Node {
                at,
                kind,
                malus: 0.0,
                cost: 0.0,
                total: 0.0,
                walked: 0.0,
                from: None,
                place: None,
                closed: false,
            });
            nodes.len() - 1
        });
        let node = &mut self.nodes[index];
        node.kind = kind;
        // `AmphibiousNodeEvaluator.prepare`: water costs nothing, dry land does.
        node.malus = match kind {
            Kind::Water if self.gait.amphibious => 0.0,
            Kind::WaterBorder if self.gait.amphibious => 4.0,
            Kind::Walkable if self.gait.amphibious => 6.0,
            _ => self.gait.malus(kind),
        };
        index
    }

    /// Where a walker which steps into the cell `at` ends up.
    fn step(&mut self, at: [i32; 3], stride: Stride) -> Landing {
        if self.floor(at) - stride.floor > JUMP_HEIGHT {
            return Landing::No;
        }
        let kind = self.kind(at);
        match kind {
            Kind::Open => self.fall(at),
            Kind::Water if !self.gait.floats && !self.gait.amphibious && !self.gait.lava => {
                self.dive(at)
            }
            _ if self.gait.malus(kind) >= 0.0 => Landing::Onto(self.node(at, kind)),
            // Nothing is climbed from these.
            Kind::Rail | Kind::DropDown | Kind::PowderSnow => Landing::No,
            Kind::Door if stride.climbs == 0 => Landing::Post(at[1]),
            Kind::Fence => Landing::Post(at[1]),
            _ if stride.climbs == 0 => Landing::No,
            _ => self.climb(at, stride),
        }
    }

    /// Up one block onto what closes the cell `at`.
    fn climb(&mut self, [x, y, z]: [i32; 3], stride: Stride) -> Landing {
        let lower = Stride {
            climbs: stride.climbs - 1,
            ..stride
        };
        let landing = self.step([x, y + 1, z], lower);
        let Landing::Onto(node) = landing else {
            return landing;
        };
        let Node { at, kind, .. } = self.nodes[node];
        let behind = [x - stride.way[0], y + 1, z - stride.way[1]];
        // Not looked at for one a block wide or more.
        let narrow = self.size[0] < 0.5;
        if narrow && matches!(kind, Kind::Open | Kind::Walkable) && self.bumps(behind, at) {
            return Landing::No;
        }
        landing
    }

    /// Whether the head meets something on the way up from the cell `behind` to the floor of
    /// `onto`.
    fn bumps(&mut self, behind: [i32; 3], onto: [i32; 3]) -> bool {
        let [half, height] = self.size;
        let [x, z] = [f64::from(behind[0]) + 0.5, f64::from(behind[2]) + 0.5];
        let bounds = Bounds {
            min: [x - half, self.floor(behind) + 0.001, z - half],
            max: [x + half, height + self.floor(onto) - 0.002, z + half],
        };
        let mover = Mover {
            bottom: bounds.min[1],
            sneaking: false,
            snowshoes: false,
            fall_distance: 0.0,
        };
        self.collider.touches(self.world, mover, bounds)
    }

    /// The height a walker stands at in the cell `at`: at the surface of water only if it swims.
    fn floor(&self, at: [i32; 3]) -> f64 {
        if self.gait.floats || self.gait.amphibious {
            floor(self.world, at)
        } else {
            ground(self.world, at)
        }
    }

    /// `tryFindFirstNonWaterBelow`: the lowest of the water cells from `at` down.
    fn dive(&mut self, at: [i32; 3]) -> Landing {
        let [x, y, z] = at;
        let mut low = at;
        for under in (self.min_y..y).rev() {
            if self.kind([x, under, z]) != Kind::Water {
                break;
            }
            low = [x, under, z];
        }
        Landing::Onto(self.node(low, Kind::Water))
    }

    /// Down from the open cell `at` to the first thing under it, as far as the walker drops.
    fn fall(&mut self, at: [i32; 3]) -> Landing {
        let [x, y, z] = at;
        for under in (self.min_y..y).rev() {
            let below = [x, under, z];
            if y - under > self.gait.drop {
                return Landing::Gap(below);
            }
            let kind = self.kind(below);
            if kind != Kind::Open {
                return if self.gait.malus(kind) >= 0.0 {
                    Landing::Onto(self.node(below, kind))
                } else {
                    Landing::Gap(below)
                };
            }
        }
        Landing::Gap(at)
    }

    /// The nodes one step from the node `of`: north, east, south, west, then the diagonals.
    fn neighbours(&mut self, of: usize, out: &mut Vec<usize>) {
        out.clear();
        let Node { at, malus, .. } = self.nodes[of];
        let [x, y, z] = at;
        let over = self.kind([x, y + 1, z]);
        let headroom = self.gait.malus(over) >= 0.0;
        let stride = Stride {
            floor: self.floor(at),
            climbs: u8::from(headroom && self.kind(at) != Kind::Sticky),
            way: [0, 0],
        };
        // Straight up and down, from water into water.
        if self.gait.amphibious {
            for dy in [1, -1] {
                let next = [x, y + dy, z];
                if y + dy >= self.min_y && self.kind(next) == Kind::Water {
                    let node = self.node(next, Kind::Water);
                    if !self.nodes[node].closed {
                        out.push(node);
                    }
                }
            }
        }
        let ways = [[0, -1], [1, 0], [0, 1], [-1, 0]];
        let sides = ways.map(|way| {
            let side = self.step([x + way[0], y, z + way[1]], Stride { way, ..stride });
            match side {
                Landing::Onto(node) if !self.nodes[node].closed => out.push(node),
                // Out of a cell where it should not be, a walker takes any way.
                Landing::Gap(gap) if malus < 0.0 => {
                    let node = self.node(gap, Kind::Blocked);
                    if !self.nodes[node].closed {
                        self.nodes[node].malus = Kind::Blocked.malus();
                        out.push(node);
                    }
                }
                _ => {}
            }
            side
        });
        for (first, way) in ways.into_iter().enumerate() {
            let second = (first + 1) % 4;
            if self.doorway(sides[first])
                || self.doorway(sides[second])
                || !self.corner_is_clear([sides[first], sides[second]], y)
            {
                continue;
            }
            let at = [
                x + way[0] + ways[second][0],
                y,
                z + way[1] + ways[second][1],
            ];
            if let landing @ Landing::Onto(node) = self.step(at, Stride { way, ..stride })
                && !self.doorway(landing)
                && !self.nodes[node].closed
                && self.nodes[node].malus >= 0.0
            {
                out.push(node);
            }
        }
    }

    /// Whether a walker at height `y` can cut the corner between the landings of two sides.
    fn corner_is_clear(&self, sides: [Landing; 2], y: i32) -> bool {
        // A walker under half a block wide gets between two posts.
        let posts = self.size[0] < 0.25
            && sides
                .iter()
                .all(|side| matches!(side, Landing::Post(at) if *at == y));
        // Over a block wide, nothing which costs is brushed past on a diagonal.
        let costs =
            |side: &Landing| matches!(side, Landing::Onto(node) if self.nodes[*node].malus > 0.0);
        if self.size[0] > 0.5 && sides.iter().any(costs) {
            return false;
        }
        posts
            || sides.iter().all(|side| match *side {
                Landing::Onto(node) => {
                    let node = &self.nodes[node];
                    node.at[1] < y || node.at[1] == y && node.malus >= 0.0
                }
                Landing::Gap(at) => at[1] < y,
                Landing::Post(_) | Landing::No => false,
            })
    }
}

/// Whether `state` is a door which creatures open and close by themselves.
pub(crate) fn opened_by_mobs(state: BlockState) -> bool {
    tagged(state.block(), "minecraft:mob_interactable_doors")
}

/// `findPath` from the cell `start` to within one block of `target`: the cells to go through,
/// those of the nearest point reached when it cannot be; and how many nodes were looked at.
pub(crate) fn find(
    world: &impl BlockView,
    collider: &mut Collider,
    min_y: i32,
    size: [f64; 2],
    start: [i32; 3],
    target: [i32; 3],
    gait: Gait,
) -> (Vec<[i32; 3]>, usize) {
    let length = gait.range.max(LEAST_LENGTH);
    let most_nodes = (length * NODES_PER_BLOCK).floor() as usize;
    let mut search = Search {
        world,
        collider,
        min_y,
        size,
        gait,
        nodes: Vec::new(),
        found: HashMap::new(),
        kinds: HashMap::new(),
    };
    let first = search.node(start, kind_for_body(world, start, size, gait.doors));
    let mut open = Open::default();
    let mut closest = (distance(start, target), first);
    search.nodes[first].total = closest.0;
    open.push(&mut search.nodes, first);
    let mut around = Vec::with_capacity(8);
    let mut popped = 0;
    while let Some(current) = open.pop(&mut search.nodes) {
        popped += 1;
        if popped >= most_nodes {
            break;
        }
        search.nodes[current].closed = true;
        let here = search.nodes[current];
        let manhattan: i32 = (0..3).map(|i| (target[i] - here.at[i]).abs()).sum();
        if manhattan <= 1 {
            break;
        }
        // Vanilla stops here too at `length` from the start, which the bound on the length walked,
        // never the shorter of the two, has seen to.
        search.neighbours(current, &mut around);
        for &next in &around {
            let node = search.nodes[next];
            let step = distance(here.at, node.at);
            let walked = here.walked + step;
            search.nodes[next].walked = walked;
            let cost = here.cost + step + node.malus;
            if f64::from(walked) >= length || (node.place.is_some() && cost >= node.cost) {
                continue;
            }
            let left = distance(node.at, target);
            if left < closest.0 {
                closest = (left, next);
            }
            let total = cost + left * 1.5;
            let node = &mut search.nodes[next];
            node.from = Some(current);
            node.cost = cost;
            match node.place {
                Some(place) => {
                    let before = node.total;
                    node.total = total;
                    if total < before {
                        open.rise(&mut search.nodes, place);
                    } else {
                        open.sink(&mut search.nodes, place);
                    }
                }
                None => {
                    node.total = total;
                    open.push(&mut search.nodes, next);
                }
            }
        }
    }
    let mut way = Vec::new();
    // Reached or not, the way leads to the nearest node seen, which may not have been looked at.
    let mut at = Some(closest.1);
    while let Some(node) = at {
        way.push(search.nodes[node].at);
        at = search.nodes[node].from;
    }
    way.reverse();
    (way, popped)
}

#[cfg(test)]
pub(super) mod tests;
