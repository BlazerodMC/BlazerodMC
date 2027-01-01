//! `TeleportCommand`, of players, of items on the ground and of creatures.

use super::rotate::Stance;
use blazerod_protocol::commands::EntityFlags;
use blazerod_protocol::play::clientbound::Relatives;
use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Tree, Value, Vec3};
use crate::entities::Entity;
use crate::game::travel::Travel;
use crate::game::{Game, wrap_degrees};
use crate::hanging::Frame;

/// Where an entity goes (`performTeleport`): the pitch and the yaw as the command gives
/// them, and which of them are relative.
#[derive(Clone, Copy)]
struct Destination {
    position: [f64; 3],
    rotation: Option<[f32; 2]>,
    /// Of x, y and z.
    relative: [bool; 3],
    /// Of the pitch and of the yaw.
    turns: [bool; 2],
}

/// The bits of `Relative`: the position, the yaw, the pitch, the velocity.
const POSITION: u16 = 1;
const YAW: u16 = 1 << 3;
const PITCH: u16 = 1 << 4;
const VELOCITY: u16 = 1 << 5;

/// `Level.isInSpawnableBounds`, and what vanilla lets through: a position which is not a
/// number, as local coordinates of an infinite length give.
fn in_bounds([x, y, z]: [f64; 3]) -> bool {
    let horizontal = |v: f64| (-30_000_000.0..30_000_000.0).contains(&v);
    horizontal(x) && (-20_000_000.0..20_000_000.0).contains(&y) && horizontal(z)
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let entity = |single| {
        ArgumentType::Entity(EntityFlags {
            single,
            players_only: false,
        })
    };
    let teleport = tree.literal(root, "teleport");
    tree.require(teleport, 2);
    let location = tree.argument(teleport, "location", ArgumentType::Vec3);
    tree.executes(location, Action::Teleport);
    let destination = tree.argument(teleport, "destination", entity(true));
    tree.executes(destination, Action::Teleport);
    let targets = tree.argument(teleport, "targets", entity(false));
    let location = tree.argument(targets, "location", ArgumentType::Vec3);
    tree.executes(location, Action::Teleport);
    let rotation = tree.argument(location, "rotation", ArgumentType::Rotation);
    tree.executes(rotation, Action::Teleport);
    let facing = tree.literal(location, "facing");
    let faced = tree.literal(facing, "entity");
    let faced = tree.argument(faced, "facingEntity", entity(true));
    tree.executes(faced, Action::Teleport);
    let anchor = tree.argument(faced, "facingAnchor", ArgumentType::Anchor);
    tree.executes(anchor, Action::Teleport);
    let point = tree.argument(facing, "facingLocation", ArgumentType::Vec3);
    tree.executes(point, Action::Teleport);
    let destination = tree.argument(targets, "destination", entity(true));
    tree.executes(destination, Action::Teleport);
    let tp = tree.literal(root, "tp");
    tree.require(tp, 2);
    tree.redirect(tp, teleport, None);
}

impl Game {
    /// Asks for the change of dimension of a player, at `to`. Nothing else than a player
    /// changes dimension yet: false for it, as for a place out of the world.
    fn teleport_to(&mut self, id: i32, there: usize, to: Destination) -> bool {
        let Some(playing) = self.player(id) else {
            return false;
        };
        if !in_bounds(to.position) {
            return false;
        }
        // One who is dead stays where they fell, and nothing is said of it (`teleport` of a
        // removed entity).
        if playing.player.health <= 0.0 {
            return true;
        }
        let own = [playing.player.yaw, playing.player.pitch];
        // The destination has the pitch first, a player the yaw.
        let rotation = match to.rotation {
            Some([pitch, yaw]) => [wrap_degrees(yaw), wrap_degrees(pitch).clamp(-90.0, 90.0)],
            None => own,
        };
        self.travels.push(Travel {
            id,
            to: there,
            place: Some((to.position, rotation)),
            portal: None,
            pearl: false,
        });
        true
    }

    pub(super) fn teleport_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let argument = |wanted: &str| {
            let found = arguments.iter().find(|(name, _)| *name == wanted);
            found.map(|(_, value)| value)
        };
        let missing = || Text::translatable("argument.entity.notfound.entity");
        let targets = match argument("targets") {
            Some(Value::Selector(selector)) => self.find_entities(source, selector),
            _ => match source.entity {
                Some(id) => vec![id],
                None => {
                    let message = Text::translatable("permissions.requires.entity");
                    return self.fail(source, message, output);
                }
            },
        };
        if targets.is_empty() {
            return self.fail(source, missing(), output);
        }
        let single = (targets.len() == 1)
            .then(|| self.turned(targets[0]))
            .flatten()
            .map(|turned| turned.name);
        let count = i32::try_from(targets.len()).unwrap_or(i32::MAX);

        if let Some(Value::Selector(destination)) = argument("destination") {
            let Some((destination, _)) = self.single(source, destination) else {
                return self.fail(source, missing(), output);
            };
            if let Some(refused) = self.stays(&targets, self.level_of(destination)) {
                return self.fail(source, refused, output);
            }
            // Read for each: the destination may be among those which move.
            for &id in &targets {
                let Some(to) = self.turned(destination) else {
                    break;
                };
                let to = Destination {
                    position: to.position,
                    rotation: Some(to.rotation),
                    relative: [false; 3],
                    turns: [false; 2],
                };
                if !self.teleport_in(id, self.level_of(destination), to) {
                    let message = Text::translatable("commands.teleport.invalidPosition");
                    return self.fail(source, message, output);
                }
            }
            let Some(name) = self.turned(destination).map(|turned| turned.name) else {
                return;
            };
            let message = match single {
                Some(one) => Text::translatable("commands.teleport.success.entity.single").arg(one),
                None => Text::translatable("commands.teleport.success.entity.multiple").arg(count),
            };
            return self.succeed(source, message.arg(name), true, count, output);
        }

        let Some(&Value::Vec3(location)) = argument("location") else {
            return;
        };
        let stance = self.stance(source);
        let Stance {
            rotation: looking, ..
        } = stance;
        let position = stance.place(location);
        let relative = match location {
            Vec3::World(all) => all.map(|(relative, _)| relative),
            Vec3::Local(_) => [true; 3],
        };
        // Without a rotation, everyone keeps their own.
        let (rotation, turns) = match argument("rotation") {
            Some(&Value::Rotation([yaw, pitch])) => {
                let asked = [pitch, yaw];
                #[allow(clippy::cast_possible_truncation)]
                let angle = |axis: usize| {
                    let (relative, value) = asked[axis];
                    match relative {
                        true => (value + f64::from(looking[axis])) as f32,
                        false => value as f32,
                    }
                };
                (
                    Some([angle(0), angle(1)]),
                    asked.map(|(relative, _)| relative),
                )
            }
            _ => (None, [true; 2]),
        };
        let faced = match argument("facingEntity") {
            Some(Value::Selector(faced)) => {
                let anchor = argument("facingAnchor");
                let Some(faced) = self.faced_entity(source, faced, anchor) else {
                    return self.fail(source, missing(), output);
                };
                Some(faced)
            }
            _ => None,
        };
        let point = match argument("facingLocation") {
            Some(&Value::Vec3(point)) => Some(stance.place(point)),
            _ => None,
        };
        let to = Destination {
            position,
            rotation,
            relative,
            turns,
        };
        // Where the command runs, which `execute in` changes.
        let there = source.dimension;
        if let Some(refused) = self.stays(&targets, there) {
            return self.fail(source, refused, output);
        }
        for &id in &targets {
            if !self.teleport_in(id, there, to) {
                let message = Text::translatable("commands.teleport.invalidPosition");
                return self.fail(source, message, output);
            }
            if let Some(faced) = faced {
                self.face_entity(id, source.anchored, faced);
            } else if let Some(point) = point {
                self.face(id, source.anchored, point, None);
            }
        }
        // `%f`.
        let message = match single {
            Some(one) => Text::translatable("commands.teleport.success.location.single").arg(one),
            None => Text::translatable("commands.teleport.success.location.multiple").arg(count),
        };
        let message = position.iter().fold(message, |message, coordinate| {
            message.arg(format!("{coordinate:.6}"))
        });
        self.succeed(source, message, true, count, output);
    }

    /// What refuses to bring `targets` to the dimension of rank `there`: vanilla takes
    /// any entity along, here players alone change dimension yet. Nobody moves then.
    fn stays(&self, targets: &[i32], there: usize) -> Option<Text> {
        let stuck = |&id: &i32| self.player(id).is_none() && self.level_of(id) != there;
        targets
            .iter()
            .any(stuck)
            .then(|| Text::literal("Only players change dimension on this server yet"))
    }

    /// The rank of the dimension of `id`.
    fn level_of(&self, id: i32) -> usize {
        self.elsewhere(id).unwrap_or_else(|| self.rank())
    }

    /// `to` in the dimension of rank `there`: a change of dimension for who is not in it, which
    /// players alone make.
    fn teleport_in(&mut self, id: i32, there: usize, to: Destination) -> bool {
        let here = self.level_of(id);
        if here == there {
            let moved = self.in_level(here, |game| game.teleport_entity(id, to));
            return moved == Some(true);
        }
        self.teleport_to(id, there, to)
    }

    /// `performTeleport`: whether the destination is one an entity can be at.
    fn teleport_entity(&mut self, id: i32, to: Destination) -> bool {
        if !in_bounds(to.position) {
            return false;
        }
        let Some(before) = self.turned(id) else {
            return true;
        };
        // What the packet carries, computed before a sleeper gets up.
        let change: [f64; 3] = std::array::from_fn(|axis| match to.relative[axis] {
            true => to.position[axis] - before.position[axis],
            false => to.position[axis],
        });
        let mut turns = to.turns;
        let turn: [f32; 2] = std::array::from_fn(|axis| {
            let angle = to.rotation.map_or(before.rotation[axis], |all| all[axis]);
            let angle = match turns[axis] {
                true => angle - before.rotation[axis],
                false => angle,
            };
            let angle = wrap_degrees(angle);
            if angle.is_finite() {
                return angle;
            }
            // `setYRot` ignores what is not a number: the angle stays.
            turns[axis] = true;
            0.0
        });
        // `ServerPlayer.teleportTo`.
        if self
            .players
            .get(&id)
            .is_some_and(|p| p.player.sleeping.is_some())
        {
            self.wake(id, true);
        }
        let bit = |set: bool, bit: u16| if set { bit } else { 0 };
        let mut relatives = bit(turns[1], YAW) | bit(turns[0], PITCH);
        for (axis, &relative) in to.relative.iter().enumerate() {
            relatives |= bit(relative, (POSITION | VELOCITY) << axis);
        }
        // `PositionMoveRotation.calculateAbsolute`.
        let place = |from: [f64; 3]| {
            std::array::from_fn(|axis| match to.relative[axis] {
                true => from[axis] + change[axis],
                false => change[axis],
            })
        };
        let angle = |axis: usize, from: f32| match turns[axis] {
            true => from + turn[axis],
            false => turn[axis],
        };
        // What is left of the velocity: across what is relative, never up or down.
        let keep = |[x, _, z]: [f64; 3]| {
            let kept = |axis: usize, v: f64| if to.relative[axis] { v } else { 0.0 };
            [kept(0, x), 0.0, kept(2, z)]
        };
        // `teleportTo` gets off.
        self.get_off(id);
        if let Some(playing) = self.players.get_mut(&id) {
            let player = &mut playing.player;
            player.position = place(player.position);
            player.yaw = angle(1, player.yaw);
            player.pitch = angle(0, player.pitch).clamp(-90.0, 90.0);
            player.on_ground = true;
            let velocity = keep(playing.body.velocity);
            let [yaw, pitch] = [turn[1], turn[0]];
            playing.teleport_relatively(change, [yaw, pitch], Relatives(relatives));
            playing.body.velocity = velocity;
            playing.body.moved = true;
            playing.reset_position();
        } else if let Some(at) = self.entities.store.index(id) {
            let entity = &mut self.entities.store.entry_mut(at).entity;
            entity.turn(|[pitch, yaw]| [angle(0, pitch).clamp(-90.0, 90.0), angle(1, yaw)]);
            if let Entity::Frame(frame) = entity {
                // What hangs goes by whole cells, and keeps its ways.
                let to = place(frame.position);
                self.frame_shows(id, true);
                if let Some(frame) = self.entities.store.get_mut::<Frame>(id) {
                    frame.move_to(to);
                }
                self.frame_shows(id, false);
                self.entity_moved(id);
                return true;
            }
            let body = entity.body_mut();
            body.position = place(body.position);
            body.velocity = keep(body.velocity);
            body.on_ground = true;
            if let Entity::Mob(mob) = entity {
                mob.head_yaw = mob.yaw;
                mob.control.hold();
            }
            self.entity_moved(id);
        }
        true
    }
}
