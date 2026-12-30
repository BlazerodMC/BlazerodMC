//! The way from a creature to a cell: `PathFinder` and `WalkNodeEvaluator`, for a walker which
//! floats, is one block wide and two high in cells, and does not open doors.

use std::collections::HashMap;
use std::sync::LazyLock;

use blazerod_data::{Block, BlockState, properties};

use super::tagged;
use crate::body::state_at;
use crate::collision::{BlockView, Bounds, Collider, Mover};

/// `followRange`, the longest way, and the nodes looked at for it (`followRange * 16`).
const RANGE: f64 = 16.0;
const MOST_NODES: usize = 256;
/// `getMaxFallDistance` of a creature with no target.
const FALL: i32 = 3;
/// `getMobJumpHeight`: a step of 0.6 is below it.
const JUMP_HEIGHT: f64 = 1.125;

/// `PathType`, those which a cow tells apart. What only differs by its name is `Passable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Open,
    Walkable,
    Blocked,
    Passable,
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
    Sticky,
    Leaves,
}

impl Kind {
    /// `getPathfindingMalus` of a cow (`Animal` keeps out of fire); negative: no way through.
    pub(crate) fn malus(self) -> f32 {
        match self {
            Self::Open | Self::Walkable | Self::Passable | Self::DropDown => 0.0,
            Self::Water | Self::WaterBorder | Self::DamagingNear | Self::Sticky => 8.0,
            Self::FireNear => 16.0,
            // A rail is only walked on by a creature which stands on one already: not handled.
            Self::Blocked | Self::PowderSnow | Self::Fence | Self::Lava | Self::Rail => -1.0,
            Self::Fire | Self::Damaging | Self::Leaves => -1.0,
        }
    }
}

/// `isBurningBlock`.
fn burns(state: BlockState) -> bool {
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
        ("minecraft:pathfinding/damage_cautious", Kind::Passable),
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
        return if open { Kind::Passable } else { Kind::Fence };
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
        under @ (Kind::Fire | Kind::Damaging | Kind::Sticky) => under,
        Kind::PowderSnow | Kind::DropDown | Kind::Passable => Kind::Passable,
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
                            _ => {}
                        }
                    }
                }
            }
            Kind::Walkable
        }
    }
}

/// `getPathTypeOfMob`: the worst of the two cells which the body takes.
fn kind_for_body(world: &impl BlockView, at: [i32; 3]) -> Kind {
    let feet = kind_at(world, at);
    let head = kind_at(world, [at[0], at[1] + 1, at[2]]);
    if feet == head {
        return feet;
    }
    if feet == Kind::Fence || head == Kind::Fence {
        return Kind::Fence;
    }
    // One cell with no way through closes the whole.
    if let Some(closed) = [feet, head].into_iter().find(|kind| kind.malus() < 0.0) {
        return closed;
    }
    let rank = |kind: Kind| (kind.malus(), kind);
    let worst = if rank(head).partial_cmp(&rank(feet)) == Some(std::cmp::Ordering::Greater) {
        head
    } else {
        feet
    };
    if feet == Kind::Open && worst.malus() == 0.0 {
        Kind::Open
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

struct Search<'a, V: BlockView> {
    world: &'a V,
    collider: &'a mut Collider,
    min_y: i32,
    /// Half the width and the height of the walker.
    size: [f64; 2],
    nodes: Vec<Node>,
    found: HashMap<[i32; 3], usize>,
    kinds: HashMap<[i32; 3], Kind>,
}

/// A node, or a place seen which leads nowhere (`getBlockedNode`): it lets a diagonal by.
type Step = Option<([i32; 3], Option<usize>)>;

impl<V: BlockView> Search<'_, V> {
    fn kind(&mut self, at: [i32; 3]) -> Kind {
        let world = self.world;
        *self
            .kinds
            .entry(at)
            .or_insert_with(|| kind_for_body(world, at))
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
        node.malus = node.malus.max(kind.malus());
        index
    }

    /// `findAcceptedNode`: where one ends up going towards the cell `at` from height `from`.
    fn accepted(&mut self, at: [i32; 3], jumps: u8, from: f64, way: [i32; 2]) -> Step {
        if floor(self.world, at) - from > JUMP_HEIGHT {
            return None;
        }
        let [x, y, z] = at;
        let kind = self.kind(at);
        let mut best = (kind.malus() >= 0.0).then(|| (at, Some(self.node(at, kind))));
        if kind == Kind::Walkable {
            return best;
        }
        let no_jump = matches!(
            kind,
            Kind::Fence | Kind::Rail | Kind::DropDown | Kind::PowderSnow
        );
        if best.is_none() && jumps > 0 && !no_jump {
            best = self.accepted([x, y + 1, z], jumps - 1, from, way);
            // `tryJumpOn`: the head must not meet anything where the jump starts.
            if let Some((above, Some(node))) = best
                && matches!(self.nodes[node].kind, Kind::Open | Kind::Walkable)
            {
                let [half, height] = self.size;
                let centre = [x - way[0], y + 1, z - way[1]];
                let [cx, cz] = [f64::from(centre[0]) + 0.5, f64::from(centre[2]) + 0.5];
                let bounds = Bounds {
                    min: [cx - half, floor(self.world, centre) + 0.001, cz - half],
                    max: [
                        cx + half,
                        height + floor(self.world, above) - 0.002,
                        cz + half,
                    ],
                };
                let mover = Mover {
                    bottom: bounds.min[1],
                    sneaking: false,
                    snowshoes: false,
                    fall_distance: 0.0,
                };
                if self.collider.touches(self.world, mover, bounds) {
                    return None;
                }
            }
        } else if kind == Kind::Open {
            // `tryFindFirstGroundNodeBelow`.
            for under in (self.min_y..y).rev() {
                let at = [x, under, z];
                if y - under > FALL {
                    return Some((at, None));
                }
                let kind = self.kind(at);
                if kind != Kind::Open {
                    let node = (kind.malus() >= 0.0).then(|| self.node(at, kind));
                    return Some((at, node));
                }
            }
            return Some((at, None));
        }
        best
    }

    /// `getNeighbors`.
    fn neighbours(&mut self, of: usize, out: &mut Vec<usize>) {
        out.clear();
        let [x, y, z] = self.nodes[of].at;
        let above = self.kind([x, y + 1, z]);
        let here = self.kind([x, y, z]);
        let jumps = u8::from(above.malus() >= 0.0 && here != Kind::Sticky);
        let from = floor(self.world, [x, y, z]);
        // North, east, south, west.
        let ways = [[0, -1], [1, 0], [0, 1], [-1, 0]];
        let mut sides = [None; 4];
        for (side, way) in sides.iter_mut().zip(ways) {
            *side = self.accepted([x + way[0], y, z + way[1]], jumps, from, way);
            if let Some((_, Some(node))) = *side
                && !self.nodes[node].closed
            {
                out.push(node);
            }
        }
        for (i, way) in ways.into_iter().enumerate() {
            let next = (i + 1) % 4;
            // `isDiagonalValid`: both sides must be there and no higher.
            let passable = |side: Step| {
                side.is_some_and(|(at, node)| at[1] <= y && (at[1] < y || node.is_some()))
            };
            if !passable(sides[i]) || !passable(sides[next]) {
                continue;
            }
            let at = [x + way[0] + ways[next][0], y, z + way[1] + ways[next][1]];
            if let Some((_, Some(node))) = self.accepted(at, jumps, from, way)
                && !self.nodes[node].closed
            {
                out.push(node);
            }
        }
    }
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
) -> (Vec<[i32; 3]>, usize) {
    let mut search = Search {
        world,
        collider,
        min_y,
        size,
        nodes: Vec::new(),
        found: HashMap::new(),
        kinds: HashMap::new(),
    };
    let first = search.node(start, kind_for_body(world, start));
    let mut open = Open::default();
    let mut closest = (distance(start, target), first);
    search.nodes[first].total = closest.0;
    open.push(&mut search.nodes, first);
    let mut around = Vec::with_capacity(8);
    let mut popped = 0;
    let mut end = None;
    while let Some(current) = open.pop(&mut search.nodes) {
        popped += 1;
        if popped >= MOST_NODES {
            break;
        }
        search.nodes[current].closed = true;
        let here = search.nodes[current];
        let manhattan: i32 = (0..3).map(|i| (target[i] - here.at[i]).abs()).sum();
        if manhattan <= 1 {
            end = Some(current);
            break;
        }
        if f64::from(distance(here.at, start)) >= RANGE {
            continue;
        }
        search.neighbours(current, &mut around);
        for &next in &around {
            let node = search.nodes[next];
            let step = distance(here.at, node.at);
            let walked = here.walked + step;
            search.nodes[next].walked = walked;
            let cost = here.cost + step + node.malus;
            if f64::from(walked) >= RANGE || (node.place.is_some() && cost >= node.cost) {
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
    let mut at = Some(end.unwrap_or(closest.1));
    while let Some(node) = at {
        way.push(search.nodes[node].at);
        at = search.nodes[node].from;
    }
    way.reverse();
    (way, popped)
}

#[cfg(test)]
mod tests;
