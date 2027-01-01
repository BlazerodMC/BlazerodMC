//! How the ender dragon flies: towards the place its phase wants, turning as fast as it may,
//! its eight parts trailing after what it was a few ticks before. And the ring of nodes it
//! circles the island by.

use blazerod_data::EntityType;
use blazerod_worldgen::mth;
use blazerod_worldgen::random::RandomSource;

use super::Mob;
use crate::collision::Bounds;

/// `EnderDragonPhase` ids. The others are not flown yet.
pub(crate) const HOLDING_PATTERN: i32 = 0;
pub(crate) const HOVERING: i32 = 10;

/// The width and height of each part: head, neck, body, three of the tail, two wings. Their
/// entity ids follow the dragon's in this order.
pub(crate) const PARTS: [[f64; 2]; 8] = [
    [1.0, 1.0],
    [3.0, 3.0],
    [5.0, 3.0],
    [2.0, 2.0],
    [2.0, 2.0],
    [2.0, 2.0],
    [4.0, 2.0],
    [4.0, 2.0],
];
/// The parts a hit on which counts whole.
pub(crate) const HEAD_AND_NECK: usize = 2;

/// The nodes: twelve on the outer ring, eight on the middle one, four inside.
pub(crate) const NODES: usize = 24;
/// The lowest a node is.
pub(crate) const FLOOR: i32 = 73;
/// Which nodes each one leads to, a bit each.
const LEADS: [u32; NODES] = [
    6146, 8197, 8202, 16404, 32808, 32848, 65696, 131_392, 131_712, 263_424, 526_848, 525_313,
    1_581_057, 3_166_214, 2_138_120, 6_373_424, 4_358_208, 12_910_976, 9_044_480, 9_706_496,
    15_216_640, 13_688_832, 11_763_712, 8_257_536,
];
/// Without a crystal left the flight keeps off the outer ring.
const INNER: usize = 12;

const HISTORY: usize = 64;

/// What a dragon alone keeps.
#[derive(Debug, Clone)]
pub(crate) struct Dragon {
    pub(crate) phase: i32,
    /// `DragonDeathTime` and `sitting_damage_received`.
    pub(crate) dying: i32,
    pub(crate) sat_through: f32,
    /// The heights and yaws of the last ticks (`DragonFlightHistory`).
    history: Box<[(f64, f32); HISTORY]>,
    newest: Option<usize>,
    /// `yRotA`: how fast it is turning.
    turning: f32,
    /// Where its phase wants it.
    target: Option<[f64; 3]>,
    pub(crate) nodes: Option<Box<[[i32; 3]; NODES]>>,
    /// The nodes of the way, and the next one to go to.
    way: Vec<usize>,
    next: usize,
    clockwise: bool,
    /// Where each part's foot is.
    pub(crate) parts: [[f64; 3]; 8],
}

impl Default for Dragon {
    fn default() -> Self {
        Self {
            phase: HOVERING,
            dying: 0,
            sat_through: 0.0,
            history: Box::new([(0.0, 0.0); HISTORY]),
            newest: None,
            turning: 0.0,
            target: None,
            nodes: None,
            way: Vec::new(),
            next: 0,
            clockwise: false,
            parts: [[0.0; 3]; 8],
        }
    }
}

/// The place of the node `at` on its ring, and how far over the ground it is.
pub(crate) fn node_place(at: usize) -> ([i32; 2], i32) {
    use std::f32::consts::PI;
    let (radius, step, first, over) = match at {
        0..12 => (60.0_f32, PI / 12.0, 0, 5),
        12..20 => (40.0, PI / 8.0, 12, 15),
        _ => (20.0, PI / 4.0, 20, 5),
    };
    let turn = 2.0 * (-PI + step * (at - first) as f32);
    let place = [mth::cos(turn), mth::sin(turn)].map(|c| (radius * c).floor() as i32);
    (place, over)
}

fn apart(a: [i32; 3], b: [i32; 3]) -> f32 {
    let square: f32 = (0..3).map(|i| ((b[i] - a[i]) as f32).powi(2)).sum();
    square.sqrt()
}

/// `BinaryHeap`: the open nodes by their total cost, ties broken as vanilla's.
struct Open<'a> {
    heap: Vec<usize>,
    total: &'a mut [f32; NODES],
}

impl Open<'_> {
    fn rise(&mut self, mut place: usize) {
        let node = self.heap[place];
        while place > 0 {
            let above = (place - 1) / 2;
            if self.total[node] >= self.total[self.heap[above]] {
                break;
            }
            self.heap[place] = self.heap[above];
            place = above;
        }
        self.heap[place] = node;
    }

    fn sink(&mut self, mut place: usize) {
        let node = self.heap[place];
        loop {
            let left = 2 * place + 1;
            if left >= self.heap.len() {
                break;
            }
            let lower = match self.heap.get(left + 1) {
                Some(&right) if self.total[right] <= self.total[self.heap[left]] => left + 1,
                _ => left,
            };
            if self.total[self.heap[lower]] >= self.total[node] {
                break;
            }
            self.heap[place] = self.heap[lower];
            place = lower;
        }
        self.heap[place] = node;
    }

    /// Puts `node` at `total`, whether it is open already or not.
    fn put(&mut self, node: usize, total: f32) {
        match self.heap.iter().position(|&open| open == node) {
            Some(place) => {
                let lower = total < self.total[node];
                self.total[node] = total;
                if lower {
                    self.rise(place);
                } else {
                    self.sink(place);
                }
            }
            None => {
                self.total[node] = total;
                self.heap.push(node);
                self.rise(self.heap.len() - 1);
            }
        }
    }

    fn pop(&mut self) -> Option<usize> {
        let first = *self.heap.first()?;
        let last = self.heap.pop()?;
        if !self.heap.is_empty() {
            self.heap[0] = last;
            self.sink(0);
        }
        Some(first)
    }
}

/// `findPath` from the node `from` to the node `to`, over those from `least` on: the nodes in
/// order, or to the one nearest the end if there is no way there.
pub(crate) fn way(
    nodes: &[[i32; 3]; NODES],
    from: usize,
    to: usize,
    least: usize,
) -> Option<Vec<usize>> {
    let (mut walked, mut total) = ([0.0_f32; NODES], [0.0_f32; NODES]);
    let (mut came, mut closed) = ([None; NODES], [false; NODES]);
    let mut open = Open {
        heap: Vec::new(),
        total: &mut total,
    };
    open.put(from, apart(nodes[from], nodes[to]));
    let mut closest = from;
    let back = |came: &[Option<usize>; NODES], end: usize| {
        let mut way = vec![end];
        let mut at = end;
        while let Some(before) = came[at] {
            way.push(before);
            at = before;
        }
        way.reverse();
        way
    };
    while let Some(node) = open.pop() {
        if node == to {
            return Some(back(&came, to));
        }
        if apart(nodes[node], nodes[to]) < apart(nodes[closest], nodes[to]) {
            closest = node;
        }
        closed[node] = true;
        for next in least..NODES {
            if LEADS[node] & 1 << next == 0 || closed[next] {
                continue;
            }
            let cost = walked[node] + apart(nodes[node], nodes[next]);
            if !open.heap.contains(&next) || cost < walked[next] {
                (came[next], walked[next]) = (Some(node), cost);
                open.put(next, cost + apart(nodes[next], nodes[to]));
            }
        }
    }
    (closest != from).then(|| back(&came, closest))
}

fn normalized(way: [f64; 3]) -> [f64; 3] {
    let length = way.iter().map(|c| c * c).sum::<f64>().sqrt();
    if length < 1.0e-5 {
        [0.0; 3]
    } else {
        way.map(|c| c / length)
    }
}

/// `Mth.wrapDegrees`.
fn wrapped(degrees: f32) -> f32 {
    let turned = degrees % 360.0;
    if turned >= 180.0 {
        turned - 360.0
    } else if turned < -180.0 {
        turned + 360.0
    } else {
        turned
    }
}

impl Mob {
    pub(crate) fn is_dragon(&self) -> bool {
        self.species.kind == EntityType::ENDER_DRAGON
    }

    /// `isSitting` of the phase: it hovers or sits on the podium.
    pub(crate) fn sits(&self) -> bool {
        self.dragon.phase == HOVERING
    }

    /// The box of the part `part`.
    pub(crate) fn part_bounds(&self, part: usize) -> Bounds {
        let [x, y, z] = self.dragon.parts[part];
        let [width, height] = PARTS[part];
        let half = width / 2.0;
        Bounds {
            min: [x - half, y, z - half],
            max: [x + half, y + height, z + half],
        }
    }

    /// The height and yaw of `delay` ticks ago.
    fn past(&self, delay: usize) -> (f64, f32) {
        let newest = self.dragon.newest.unwrap_or(0);
        self.dragon.history[(newest + HISTORY - delay) % HISTORY]
    }

    fn record_flight(&mut self) {
        let sample = (self.position[1], self.yaw);
        let at = match self.dragon.newest {
            Some(newest) => (newest + 1) % HISTORY,
            None => {
                self.dragon.history.fill(sample);
                0
            }
        };
        self.dragon.newest = Some(at);
        self.dragon.history[at] = sample;
    }

    /// `findClosestNode`, over those the flight may use.
    fn nearest_node(&self, nodes: &[[i32; 3]; NODES]) -> usize {
        let own = self.position.map(|c| c.floor() as i32);
        let far = |at: &usize| apart(nodes[*at], own);
        let nodes = INNER..NODES;
        nodes
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap_or(INNER)
    }

    /// `DragonHoldingPatternPhase.doServerTick`, without what it turns to besides.
    fn circle(&mut self) {
        let far = self.dragon.target.map_or(0.0, |to| {
            (0..3).map(|a| (to[a] - self.position[a]).powi(2)).sum()
        });
        // `horizontalCollision` is never set: it flies through blocks.
        if (100.0..=22500.0).contains(&far) {
            return;
        }
        // The game gives them before the tick.
        let Some(nodes) = self.dragon.nodes.clone() else {
            return;
        };
        if self.dragon.next >= self.dragon.way.len() {
            let here = self.nearest_node(&nodes);
            let mut to = here as i32;
            if self.ai.random.next_int_bounded(8) == 0 {
                self.dragon.clockwise = !self.dragon.clockwise;
                to += 6;
            }
            to += if self.dragon.clockwise { 1 } else { -1 };
            let to = INNER + ((to - INNER as i32) & 7) as usize;
            let found = way(&nodes, here, to, INNER);
            self.dragon.next = 1;
            self.dragon.way = found.unwrap_or_default();
        }
        if let Some(&node) = self.dragon.way.get(self.dragon.next) {
            self.dragon.next += 1;
            let [x, y, z] = nodes[node].map(f64::from);
            let up = f64::from(self.ai.random.next_float() * 20.0);
            self.dragon.target = Some([x, y + up, z]);
        }
    }

    /// `EnderDragon.aiStep` of one which lives, on the server.
    pub(super) fn fly_dragon(&mut self) {
        self.yaw = wrapped(self.yaw);
        self.record_flight();
        match self.dragon.phase {
            HOLDING_PATTERN => self.circle(),
            _ => {
                self.dragon.target.get_or_insert(self.body.position);
            }
        }
        if let Some(target) = self.dragon.target {
            self.fly_to(target);
        }
        (self.head_yaw, self.control.body_yaw) = (self.yaw, self.yaw);
        self.place_parts();
    }

    fn fly_to(&mut self, target: [f64; 3]) {
        let hovers = self.dragon.phase == HOVERING;
        let most = f64::from(if hovers { 1.0_f32 } else { 0.6 });
        let to: [f64; 3] = std::array::from_fn(|a| target[a] - self.position[a]);
        let far: f64 = to.iter().map(|c| c * c).sum();
        let across = (to[0] * to[0] + to[2] * to[2]).sqrt();
        let up = if across > 0.0 {
            (to[1] / across).clamp(-most, most)
        } else {
            to[1]
        };
        self.body.velocity[1] += up * 0.1;
        let aim = normalized(to);
        let turn = self.yaw * (std::f32::consts::PI / 180.0);
        let ahead = normalized([
            f64::from(mth::sin(turn)),
            self.body.velocity[1],
            f64::from(-mth::cos(turn)),
        ]);
        let dot: f64 = (0..3).map(|a| ahead[a] * aim[a]).sum();
        let dot = ((dot as f32 + 0.5) / 1.5).max(0.0);
        if to[0].abs() > f64::from(1.0e-5_f32) || to[2].abs() > f64::from(1.0e-5_f32) {
            let wanted = mth::atan2(to[0], to[2]) as f32 * (180.0 / std::f32::consts::PI);
            let turn = wrapped(180.0 - wanted - self.yaw).clamp(-50.0, 50.0);
            // `getTurnSpeed`.
            let [x, _, z] = self.body.velocity;
            let speed = (x * x + z * z).sqrt() as f32 + 1.0;
            let speed = 0.7 / speed.min(40.0) / speed;
            self.dragon.turning *= 0.8;
            self.dragon.turning += turn * speed;
            self.yaw += self.dragon.turning * 0.1;
        }
        let near = (2.0 / (far + 1.0)) as f32;
        let push = 0.06 * (dot * near + (1.0 - near));
        // `moveRelative` of a push straight ahead.
        let turn = self.yaw * (std::f32::consts::PI / 180.0);
        let input = -f64::from(push).min(1.0);
        self.body.velocity[0] -= input * f64::from(mth::sin(turn));
        self.body.velocity[2] += input * f64::from(mth::cos(turn));
        for a in 0..3 {
            self.body.position[a] += self.body.velocity[a];
        }
        let moved = normalized(self.body.velocity);
        let dot: f64 = (0..3).map(|a| moved[a] * ahead[a]).sum();
        let slide = 0.8 + 0.15 * (dot + 1.0) / 2.0;
        self.body.velocity[0] *= slide;
        self.body.velocity[1] *= f64::from(0.91_f32);
        self.body.velocity[2] *= slide;
    }

    /// Where the parts are this tick.
    fn place_parts(&mut self) {
        let radians = std::f32::consts::PI / 180.0;
        let tilt = (self.past(5).0 - self.past(10).0) as f32 * 10.0 * radians;
        let (cos_tilt, sin_tilt) = (mth::cos(tilt), mth::sin(tilt));
        let turn = self.yaw * radians;
        let (sin, cos) = (mth::sin(turn), mth::cos(turn));
        let turned = turn - self.dragon.turning * 0.01;
        let (neck_sin, neck_cos) = (mth::sin(turned), mth::cos(turned));
        let rise = if self.sits() {
            -1.0
        } else {
            (self.past(5).0 - self.past(0).0) as f32
        };
        let along = |by: f32| {
            [
                neck_sin * by * cos_tilt,
                rise + sin_tilt * by,
                -neck_cos * by * cos_tilt,
            ]
        };
        let mut offsets = [[0.0_f32; 3]; 8];
        offsets[0] = along(6.5);
        offsets[1] = along(5.5);
        offsets[2] = [sin * 0.5, 0.0, -cos * 0.5];
        offsets[6] = [cos * 4.5, 2.0, sin * 4.5];
        offsets[7] = [cos * -4.5, 2.0, sin * -4.5];
        let first = self.past(5);
        for tail in 0..3 {
            let then = self.past(12 + tail * 2);
            let bend = turn + wrapped(then.1 - first.1) * radians;
            let far = (tail + 1) as f32 * 2.0;
            offsets[3 + tail] = [
                -(sin * 1.5 + mth::sin(bend) * far) * cos_tilt,
                (then.0 - first.0) as f32 - (far + 1.5) * sin_tilt + 1.5,
                (cos * 1.5 + mth::cos(bend) * far) * cos_tilt,
            ];
        }
        let at = self.position;
        self.dragon.parts =
            offsets.map(|offset| std::array::from_fn(|a| at[a] + f64::from(offset[a])));
    }
}
