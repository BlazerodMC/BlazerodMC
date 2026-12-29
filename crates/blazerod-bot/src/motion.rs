//! Entity movements as a player sees them. The server samples them every two ticks: the packets and
//! their intermediate positions depend on tick alignment, but the path followed does not.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

use crate::diff::Line;

pub(crate) const MOVEMENT: [&str; 5] = [
    "entity_position_sync",
    "move_entity_pos",
    "move_entity_pos_rot",
    "move_entity_rot",
    "rotate_head",
];

/// In 1/4096 of a block, the unit of movement deltas (`VecDeltaCodec`).
type Position = [i64; 3];
/// The rounding of an absolute position (one unit) and of a point taken on a line.
const ROUNDING: i64 = 2;
/// A jump is only seen every other tick: the height of its apex, to within a quarter block.
const APEX: i64 = 1024;
/// Position of an entity when another packet refers to it, to within half a block.
const LANDMARK: i64 = 2048;
/// Two steps of a bot, a bit more: a packet from a normal sample goes no further.
const LONG_STEP: f64 = 0.45 * 4096.0;

/// What a bot saw of an entity.
#[derive(Debug, Default)]
struct Seen {
    path: Vec<Position>,
    on_ground: Vec<bool>,
    /// Yaw and pitch, in 1/256 of a turn.
    rotation: Vec<[i64; 2]>,
    head: Vec<i64>,
    /// The ticks of each step.
    ticks: Vec<i64>,
    start_immediately: BTreeSet<bool>,
    /// Packets that set the position instead of moving it.
    syncs: usize,
    /// Horizontal length of each packet that changes it.
    steps: Vec<f64>,
    /// Its position on arrival of a packet that refers to it.
    landmarks: Vec<(String, Position)>,
    removed: bool,
    /// The off-ground moment of its join has been set aside.
    joined: bool,
}

/// Only adds what changes.
fn change<T: PartialEq>(values: &mut Vec<T>, value: T) {
    if values.last() != Some(&value) {
        values.push(value);
    }
}

/// The numbers following each `field`, wrapper and list included.
fn numbers<const N: usize>(text: &str, field: &str) -> Vec<[f64; N]> {
    text.split(field)
        .skip(1)
        .filter_map(|rest| {
            let mut words = rest
                .split(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.' || c == 'e'))
                .filter(|word| word.parse::<f64>().is_ok());
            let mut values = [0.0; N];
            for value in &mut values {
                *value = words.next()?.parse().ok()?;
            }
            Some(values)
        })
        .collect()
}

fn number(text: &str, field: &str) -> Option<f64> {
    numbers::<1>(text, field).first().map(|[n]| *n)
}

/// The absolute positions in a text: its `Vec3`.
fn positions(text: &str) -> Vec<Position> {
    // `x:`, `y:` and `z:` of each `Vec3`, in that order.
    text.split("Vec3 {")
        .skip(1)
        .filter_map(|rest| {
            let body = rest.split('}').next()?;
            let axis = |name| number(body, name).map(|v| (v * 4096.0).round() as i64);
            Some([axis("x: ")?, axis("y: ")?, axis("z: ")?])
        })
        .collect()
}

impl Seen {
    fn place(&mut self, position: Position) {
        change(&mut self.path, position);
    }

    fn read(&mut self, name: &str, text: &str) {
        if let Some((_, rest)) = text.split_once("on_ground: ") {
            change(&mut self.on_ground, rest.starts_with("true"));
        }
        if let Some((_, rest)) = text.split_once("start_immediately: ") {
            self.start_immediately.insert(rest.starts_with("true"));
        }
        let before = self.path.last().copied();
        match name {
            "add_entity" | "entity_position_sync" => {
                positions_of(text, name).for_each(|p| self.place(p));
                self.syncs += usize::from(name != "add_entity");
                // The ticks of a stepped path follow each position.
                if text.contains("Stepped {") {
                    let ticks = numbers::<1>(text, "}, VarInt(");
                    self.ticks.extend(ticks.iter().map(|[t]| *t as i64));
                }
            }
            "move_entity_pos" | "move_entity_pos_rot" => {
                // `Linear([x, y, z])`, or the `delta: [x, y, z]` of the steps, one after the other.
                let mut deltas = numbers::<3>(text, "delta: Linear(");
                deltas.extend(numbers::<3>(text, "delta: ["));
                for delta in deltas {
                    let mut to = self.path.last().copied().unwrap_or_default();
                    for (axis, step) in to.iter_mut().zip(delta) {
                        *axis += step as i64;
                    }
                    self.place(to);
                }
                let ticks = numbers::<1>(text, "ticks: ");
                self.ticks.extend(ticks.iter().map(|[t]| *t as i64));
            }
            _ => {}
        }
        if let (Some(a), Some(b)) = (before, self.path.last())
            && a != *b
        {
            self.steps
                .push(((b[0] - a[0]) as f64).hypot((b[2] - a[2]) as f64));
        }
        // A `sync` carries degrees, the other packets `Angle` values.
        let pack = |degrees: f64| i64::from((degrees * 256.0 / 360.0).floor() as i32 as i8);
        let angle = |field: &str| {
            let value = number(text, field)?;
            Some(if name == "entity_position_sync" {
                pack(value)
            } else {
                value as i64
            })
        };
        if let (Some(y), Some(x)) = (angle("y_rot: "), angle("x_rot: ")) {
            change(&mut self.rotation, [y, x]);
        }
        if let Some(head) = angle("head_y_rot: ") {
            change(&mut self.head, head);
        }
        // A player is off the ground from the answer to their join teleport to their next tick, and
        // is only looked at every other tick: an observer sees this or not, on either server,
        // depending on when the answer arrives. Two more repositionings come with it.
        let still = self.path.len() <= 1 && self.rotation.len() <= 1;
        if still && !self.joined && self.on_ground == [false, true, false, true] {
            self.joined = true;
            self.on_ground.truncate(2);
            self.syncs = self.syncs.saturating_sub(2);
        }
    }

    /// The endpoints and the points where the direction changes.
    fn turns(&self) -> Vec<Position> {
        let mut turns: Vec<Position> = Vec::new();
        for &next in &self.path {
            while let [.., a, b] = turns[..] {
                if on_segment(a, b, next) {
                    turns.pop();
                } else {
                    break;
                }
            }
            turns.push(next);
        }
        turns
    }

    /// The longest packet, and the share of the path covered by packets that are too long: skipped
    /// sends or a freeze lengthen them without changing the path.
    fn stride(&self) -> (f64, f64) {
        let total: f64 = self.steps.iter().sum();
        let long: f64 = self.steps.iter().filter(|&&s| s > LONG_STEP).sum();
        let longest = self.steps.iter().copied().fold(0.0, f64::max);
        (longest, long / total.max(1.0))
    }

    /// The most frequent number of ticks in a step, and the largest.
    fn pace(&self) -> Option<(i64, i64)> {
        let mut counts = BTreeMap::<i64, usize>::new();
        for &ticks in &self.ticks {
            *counts.entry(ticks).or_default() += 1;
        }
        let most = counts.iter().max_by_key(|(_, count)| **count)?;
        Some((*most.0, *counts.keys().next_back()?))
    }
}

fn positions_of(text: &str, name: &str) -> impl Iterator<Item = Position> {
    let mut found = positions(text);
    if name == "add_entity" {
        found.truncate(1);
    }
    found.into_iter()
}

/// True if `b` is between `a` and `c`, within rounding.
fn on_segment(a: Position, b: Position, c: Position) -> bool {
    let sub = |p: Position, q: Position| [0, 1, 2].map(|i| (p[i] - q[i]) as f64);
    let (along, to) = (sub(c, a), sub(b, a));
    let length: f64 = along.iter().map(|v| v * v).sum();
    let t = (0..3).map(|i| along[i] * to[i]).sum::<f64>() / length.max(1.0);
    (0.0..=1.0).contains(&t) && (0..3).all(|i| (to[i] - t * along[i]).abs() <= ROUNDING as f64)
}

/// The entity numbers a packet refers to, already renumbered.
fn entities(line: &Line) -> Vec<&str> {
    let after = match line.name.as_str() {
        "remove_entities" => line.text.split("VarInt(").skip(1).collect(),
        _ => line
            .text
            .split("entity_id: ")
            .skip(1)
            .take(1)
            .collect::<Vec<_>>(),
    };
    after
        .into_iter()
        .filter_map(|rest| {
            let rest = rest.trim_start_matches("VarInt(");
            rest.split([',', ')', ' ']).next()
        })
        .collect()
}

/// Per bot and per entity.
fn observed(lines: &[Line]) -> BTreeMap<String, Seen> {
    let mut seen = BTreeMap::<String, Seen>::new();
    for line in lines {
        let name = line.name.as_str();
        let moves = name == "add_entity" || MOVEMENT.contains(&name);
        if !moves && !["swing_animation", "remove_entities"].contains(&name) {
            continue;
        }
        for id in entities(line) {
            let key = format!("{} entity {id}", line.bot);
            if moves {
                let entity = seen.entry(key).or_default();
                entity.removed &= name != "add_entity";
                // What follows a removal is not visible.
                if !entity.removed {
                    entity.read(name, &line.text);
                }
            } else if let Some(entity) = seen.get_mut(&key) {
                let at = entity.path.last().copied().unwrap_or_default();
                entity.landmarks.push((name.to_owned(), at));
                entity.removed |= name == "remove_entities";
            }
        }
    }
    seen
}

fn close(p: &Position, q: &Position, tolerance: [i64; 3]) -> bool {
    (0..3).all(|i| (p[i] - q[i]).abs() <= tolerance[i])
}

/// The same points, the apex of a jump being less precise than the others.
fn same_path(a: &[Position], b: &[Position]) -> bool {
    let apex = |i: usize| i > 0 && i + 1 < a.len() && a[i][1] > a[i - 1][1].max(a[i + 1][1]);
    a.len() == b.len()
        && (0..a.len()).all(|i| {
            let height = if apex(i) { APEX } else { ROUNDING };
            close(&a[i], &b[i], [ROUNDING, height, ROUNDING])
        })
}

pub(crate) fn compare(first: &[Line], second: &[Line]) -> Vec<String> {
    let (first, second) = (observed(first), observed(second));
    let mut differences = Vec::new();
    let keys: BTreeSet<&String> = first.keys().chain(second.keys()).collect();
    let empty = Seen::default();
    for key in keys {
        let a = first.get(key).unwrap_or(&empty);
        let b = second.get(key).unwrap_or(&empty);
        let mut differ = |what: &str, a: &dyn Debug, b: &dyn Debug| {
            differences.push(format!("{key}: {what}: {a:?} against {b:?}"));
        };
        let (from, to) = (a.turns(), b.turns());
        if !same_path(&from, &to) {
            differ("path (1/4096)", &from, &to);
        }
        let (marks, others) = (&a.landmarks, &b.landmarks);
        let marked = |(p, q): (&(String, Position), &(String, Position))| {
            p.0 == q.0 && close(&p.1, &q.1, [LANDMARK; 3])
        };
        if marks.len() != others.len() || !marks.iter().zip(others).all(marked) {
            differ("position when referred to", marks, others);
        }
        if a.on_ground != b.on_ground {
            differ("on ground", &a.on_ground, &b.on_ground);
        }
        if a.rotation != b.rotation {
            differ("rotation", &a.rotation, &b.rotation);
        }
        if a.head != b.head {
            differ("head", &a.head, &b.head);
        }
        if a.pace() != b.pace() {
            differ("ticks per step (most frequent, max)", &a.pace(), &b.pace());
        }
        if a.start_immediately != b.start_immediately {
            let (a, b) = (&a.start_immediately, &b.start_immediately);
            differ("start_immediately", a, b);
        }
        // One more depending on the instant of the first step, but never none versus one.
        if a.syncs.abs_diff(b.syncs) > 1 || (a.syncs == 0) != (b.syncs == 0) {
            differ("absolute repositionings", &a.syncs, &b.syncs);
        }
        // A slowed bot spreads its steps over more sends: at most twice as many.
        let (moves, others) = (a.steps.len(), b.steps.len());
        if moves > 2 * others + 2 || others > 2 * moves + 2 {
            differ("movement packets", &moves, &others);
        }
        // One block: a quarter second of server lag. Half the path: steps grouped now and then stay
        // far below.
        let ((longest, long), (other, others)) = (a.stride(), b.stride());
        if (longest - other).abs() > 4096.0 || (long - others).abs() > 0.5 {
            differ(
                "step length (max, share of long ones)",
                &a.stride(),
                &b.stride(),
            );
        }
    }
    differences
}

#[cfg(test)]
mod tests {
    use blazerod_data::EntityType;
    use blazerod_protocol::play::Angle;
    use blazerod_protocol::play::entity::{
        AddEntity, DeltaStep, EntityKind, EntityPositionSync, Hand, MoveEntityPos, MoveEntityRot,
        PositionPath, RemoveEntities, RotateHead, SwingAnimation, SwingKind, VecDelta,
    };
    use blazerod_protocol::play::{Clientbound, LpVec3, Vec3};
    use blazerod_protocol::{Encode, List, Uuid, VarInt};

    use crate::{client, diff};

    /// The line a bot writes for this packet.
    fn line(packet: Clientbound) -> String {
        let mut body = Vec::new();
        packet.encode(&mut body).unwrap();
        format!("Alice {}\n", client::play_line(&body))
    }

    fn moved(delta: VecDelta, on_ground: bool) -> String {
        line(Clientbound::MoveEntityPos(MoveEntityPos {
            entity_id: 2,
            delta,
            on_ground,
        }))
    }

    fn steps(x: &[i16], ticks: i32) -> VecDelta {
        VecDelta::Stepped {
            start_immediately: false,
            steps: x
                .iter()
                .map(|&x| DeltaStep {
                    ticks,
                    delta: [x, 0, 0],
                })
                .collect(),
        }
    }

    fn sync(x: f64) -> String {
        line(Clientbound::EntityPositionSync(EntityPositionSync {
            entity_id: VarInt(2),
            path: PositionPath::Stepped {
                steps: vec![(Vec3 { x, y: 0.0, z: 0.5 }, VarInt(2))],
                start_immediately: false,
            },
            y_rot: 0.0,
            x_rot: 0.0,
            head_y_rot: 0.0,
            on_ground: true,
        }))
    }

    #[test]
    fn only_the_off_ground_moment_of_a_join_is_set_aside() {
        let off = |trace: String| trace.replace("on_ground: true", "on_ground: false");
        let add = off(sync(0.5));
        let joined = add.clone() + &sync(0.5);
        let answered = joined.clone() + &off(sync(0.5)) + &sync(0.5);
        assert_eq!(diff(&answered, &joined), Vec::<String>::new());
        assert_eq!(diff(&joined, &answered), Vec::<String>::new());
        // Twice, or once the entity has moved: something else.
        let twice = answered.clone() + &off(sync(0.5)) + &sync(0.5);
        assert!(!diff(&twice, &joined).is_empty());
        let walked = joined.clone() + &sync(1.5);
        let later = walked.clone() + &off(sync(1.5)) + &sync(1.5);
        assert!(!diff(&later, &walked).is_empty());
    }

    #[test]
    fn a_push_not_sent_at_once_is_known_only_without_its_motion() {
        let still = sync(0.5);
        let pushed =
            still.clone() + &still.replace("start_immediately: false", "start_immediately: true");
        let motion = "Alice play set_entity_motion M { entity_id: VarInt(2), y: -0.0783739241897089, z: 0 }\n";
        let (new, known) = crate::compare(&(pushed.clone() + motion), &still);
        assert_eq!((new.len(), known.len()), (0, 2), "{new:?} {known:?}");
        // The motion is sent as vanilla does, or there is none: only the flag is wrong.
        for both in [motion, ""] {
            let (new, known) = crate::compare(&(pushed.clone() + both), &(still.clone() + both));
            assert!(new.len() == 1 && known.is_empty(), "{new:?} {known:?}");
        }
    }

    /// Starts at 0.5, goes up to 1.5 and back, with the packets split as requested.
    fn walk(first: f64, out: &[i16], back: &[i16]) -> String {
        let mut trace = sync(0.5) + &sync(first);
        for &x in out.iter().chain(back) {
            trace += &moved(steps(&[x], 2), true);
        }
        trace
    }

    #[test]
    fn the_same_path_sampled_otherwise_is_not_a_difference() {
        let a = walk(0.7, &[819, 1638, 819], &[-1638, -1639, -819]);
        let b = walk(0.9, &[1638, 819], &[-819, -1638, -1639]);
        assert_eq!(diff(&a, &b), Vec::<String>::new());
    }

    #[test]
    fn another_path_pace_or_ground_is_a_difference() {
        let good = walk(0.7, &[819, 1638, 819], &[-1638, -1639, -819]);
        for (from, to) in [
            ("delta: [819, 0, 0]", "delta: [819, 0, 9]"),
            ("delta: [-1638, 0, 0]", "delta: [-1024, 0, 0]"),
            ("ticks: 2", "ticks: 7"),
            ("on_ground: true", "on_ground: false"),
        ] {
            assert!(good.contains(from), "{good}");
            assert!(!diff(&good, &good.replace(from, to)).is_empty(), "{to}");
        }
        // The form without steps is read too.
        let linear = |x| sync(0.5) + &moved(VecDelta::Linear([x, 0, 0]), true);
        assert!(!diff(&linear(819), &linear(2457)).is_empty());
    }

    /// The only expected difference between two traces: one comparison per case.
    fn only(what: &str, a: &str, b: &str) {
        let found = diff(a, b);
        assert!(
            found.len() == 1 && found[0].contains(what),
            "{what}: {found:?}"
        );
    }

    #[test]
    fn each_comparison_stands_alone() {
        let start = sync(0.5);
        let turn = |yaw: i8| {
            start.clone()
                + &line(Clientbound::MoveEntityRot(MoveEntityRot {
                    entity_id: VarInt(2),
                    on_ground: true,
                    y_rot: Angle(yaw),
                    x_rot: Angle(0),
                }))
        };
        only(": rotation", &turn(64), &turn(32));
        let head = |yaw: i8| {
            start.clone()
                + &line(Clientbound::RotateHead(RotateHead {
                    entity_id: VarInt(2),
                    head_y_rot: Angle(yaw),
                }))
        };
        only(": head", &head(64), &head(32));
        // The same arrival, set or walked: no repositioning versus one.
        let ran = moved(steps(&[819], 2), true);
        let added = line(Clientbound::AddEntity(AddEntity {
            entity_id: VarInt(2),
            uuid: Uuid(1),
            kind: EntityKind(EntityType::from_name("minecraft:player").unwrap()),
            position: Vec3 {
                x: 0.5,
                y: 0.0,
                z: 0.5,
            },
            movement: LpVec3::default(),
            x_rot: Angle(0),
            y_rot: Angle(0),
            head_y_rot: Angle(0),
            data: VarInt(0),
        }));
        only(
            "repositionings",
            &(added.clone() + &ran),
            &(added + &sync(0.7)),
        );
        let pushed =
            (start.clone() + &ran).replace("start_immediately: false", "start_immediately: true");
        only("start_immediately", &(start.clone() + &ran), &pushed);
        let in_steps =
            |x: i16, count: usize| start.clone() + &moved(steps(&[x], 2), true).repeat(count);
        only("movement packets", &in_steps(1600, 2), &in_steps(100, 32));
        // Every other send skipped, then a freeze: the path is the same.
        only("step length", &in_steps(1638, 4), &in_steps(3276, 2));
        let frozen = in_steps(819, 10) + &moved(steps(&[8190], 2), true);
        only("step length", &in_steps(819, 20), &frozen);
    }

    #[test]
    fn a_move_on_the_other_side_of_a_swing_or_a_removal_is_a_difference() {
        let swing = line(Clientbound::SwingAnimation(SwingAnimation {
            entity_id: VarInt(2),
            hand: Hand::Main,
            kind: SwingKind::Whack,
            duration: VarInt(6),
        }));
        let remove = line(Clientbound::RemoveEntities(RemoveEntities {
            entity_ids: List(vec![VarInt(2)]),
        }));
        let there: String = moved(steps(&[1638], 2), true).repeat(3);
        for mark in [swing, remove] {
            let good = sync(0.5) + &there + &mark;
            for bad in [
                sync(0.5) + &mark + &there,
                mark.clone() + &sync(0.5) + &there,
            ] {
                assert!(!diff(&good, &bad).is_empty(), "{bad}");
            }
        }
    }

    #[test]
    fn the_height_of_a_jump_seen_every_other_tick_is_approximate() {
        let jump = |top: i16| {
            let up = |y| moved(VecDelta::Linear([0, y, 0]), true);
            sync(0.5) + &up(top) + &up(-top)
        };
        assert_eq!(diff(&jump(5116), &jump(5128)), Vec::<String>::new());
        assert!(!diff(&jump(5116), &jump(2000)).is_empty());
    }
}
