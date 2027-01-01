//! `RotateCommand`: `Entity.forceSetRotation` and `lookAt` of a player, of an item on the
//! ground or of a creature.

use blazerod_protocol::VarInt;
use blazerod_protocol::commands::EntityFlags;
use blazerod_protocol::play::clientbound::{LookedAt, PlayerLookAt, PlayerRotation};
use blazerod_protocol::play::{Clientbound, Vec3};
use blazerod_text::Text;
use blazerod_worldgen::mth;

use super::kill::stored_display_name;
use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Selector, Tree, Value, Vec3 as Coordinates};
use crate::entities::Entity;
use crate::game::{Game, decorated_name, wrap_degrees};

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let single = ArgumentType::Entity(EntityFlags {
        single: true,
        players_only: false,
    });
    let rotate = tree.literal(root, "rotate");
    tree.require(rotate, 2);
    let target = tree.argument(rotate, "target", single);
    let rotation = tree.argument(target, "rotation", ArgumentType::Rotation);
    tree.executes(rotation, Action::Rotate);
    let facing = tree.literal(target, "facing");
    let entity = tree.literal(facing, "entity");
    let faced = tree.argument(entity, "facingEntity", single);
    tree.executes(faced, Action::Rotate);
    let anchor = tree.argument(faced, "facingAnchor", ArgumentType::Anchor);
    tree.executes(anchor, Action::Rotate);
    let location = tree.argument(facing, "facingLocation", ArgumentType::Vec3);
    tree.executes(location, Action::Rotate);
}

/// What `rotate` and `teleport` read of an entity.
pub(super) struct Turned {
    pub(super) name: Text,
    pub(super) position: [f64; 3],
    pub(super) eyes: f64,
    /// Pitch and yaw.
    pub(super) rotation: [f32; 2],
}

impl Turned {
    /// The point of `EntityAnchorArgument.Anchor.apply`.
    fn anchor(&self, eyes: bool) -> [f64; 3] {
        let [x, y, z] = self.position;
        let up = if eyes { self.eyes } else { 0.0 };
        [x, y + up, z]
    }
}

/// `Entity.lookAt`: the pitch and the yaw which face `to` from `from`.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn toward(from: [f64; 3], to: [f64; 3]) -> [f32; 2] {
    let [x, y, z] = std::array::from_fn(|axis| to[axis] - from[axis]);
    let flat = (x * x + z * z).sqrt();
    let degrees = |radians: f64| radians * 180.0 / f64::from(std::f32::consts::PI);
    [
        wrap_degrees(-degrees(mth::atan2(y, flat)) as f32),
        wrap_degrees(degrees(mth::atan2(z, x)) as f32 - 90.0),
    ]
}

/// The place, the turn (pitch and yaw) and the dimension of a source.
pub(super) struct Stance {
    pub position: [f64; 3],
    pub rotation: [f32; 2],
    pub dimension: &'static str,
    /// The anchor: the eyes of the entity after `anchored eyes`, else the position.
    pub anchor: [f64; 3],
}

impl Stance {
    /// `Coordinates.getPosition`: what `^` counts from is the anchor.
    pub(super) fn place(&self, asked: Coordinates) -> [f64; 3] {
        let from = match asked {
            Coordinates::Local(_) => self.anchor,
            Coordinates::World(_) => self.position,
        };
        asked.place(from, self.rotation)
    }
}

impl Game {
    pub(super) fn turned(&self, id: i32) -> Option<Turned> {
        if let Some(playing) = self.player(id) {
            return Some(Turned {
                name: decorated_name(playing),
                position: playing.player.position,
                eyes: playing.size().eye.into(),
                rotation: [playing.player.pitch, playing.player.yaw],
            });
        }
        let entity = self.stored(id)?;
        Some(Turned {
            name: stored_display_name(entity),
            position: entity.body().position,
            eyes: entity.eyes(),
            rotation: entity.rotation(),
        })
    }

    /// `setYRot` and `setXRot`, of a pitch within a quarter turn: what is not finite changes
    /// nothing.
    fn set_rotation(&mut self, id: i32, [pitch, yaw]: [f32; 2]) {
        let set = |to: &mut f32, value: f32| {
            if value.is_finite() {
                *to = value;
            }
        };
        if self.elsewhere(id).is_some() {
            self.at_player(id, |game| game.set_rotation(id, [pitch, yaw]));
            return;
        }
        if let Some(playing) = self.player_mut(id) {
            set(&mut playing.player.pitch, pitch);
            set(&mut playing.player.yaw, yaw);
        } else if let Some(at) = self.entities.store.index(id) {
            let entity = &mut self.entities.store.entry_mut(at).entity;
            entity.turn(|[mut old_pitch, mut old_yaw]| {
                set(&mut old_pitch, pitch);
                set(&mut old_yaw, yaw);
                [old_pitch, old_yaw]
            });
            if let Entity::Mob(mob) = entity {
                set(&mut mob.head_yaw, yaw);
                mob.control.hold();
            }
        }
    }

    fn turn_packet(&mut self, id: i32, packet: &Clientbound) {
        if let Some(playing) = self.player_mut(id) {
            playing.send(packet);
        }
    }

    /// The only entity `selector` names.
    pub(super) fn single(&mut self, source: &Source, selector: &Selector) -> Option<(i32, Turned)> {
        let id = *self.find_entities(source, selector).first()?;
        Some((id, self.turned(id)?))
    }

    /// Where a command runs from, the only thing to ask: a sign's command is at the sign,
    /// looking south, the sender's is where they stand, and the console's at the lower
    /// corner of the spawn block, looking south.
    pub(super) fn stance(&self, source: &Source) -> Stance {
        let (position, rotation) = match source.at {
            Some(at) => (at, source.looking),
            None => source.player.and_then(|id| self.turned(id)).map_or_else(
                || (self.rules.spawn.pos.map(f64::from), [0.0; 2]),
                |sender| (sender.position, sender.rotation),
            ),
        };
        let eyes = source
            .entity
            .filter(|_| source.anchored)
            .and_then(|id| self.turned(id))
            .map_or(0.0, |entity| entity.eyes);
        Stance {
            position,
            rotation,
            anchor: [position[0], position[1] + eyes, position[2]],
            dimension: crate::game::LEVELS[source.dimension],
        }
    }

    /// `LookAt.perform`: `id` faces `point`, from their feet or from their eyes.
    pub(super) fn face(
        &mut self,
        id: i32,
        from_eyes: bool,
        point: [f64; 3],
        entity: Option<LookedAt>,
    ) {
        let Some(turned) = self.turned(id) else {
            return;
        };
        self.set_rotation(id, toward(turned.anchor(from_eyes), point));
        let [x, y, z] = point;
        let packet = PlayerLookAt {
            from: VarInt(from_eyes.into()),
            position: Vec3 { x, y, z },
            entity,
        };
        self.turn_packet(id, &Clientbound::PlayerLookAt(packet));
    }

    /// What `facing entity <facingEntity> [<facingAnchor>]` faces: `None` if there is no
    /// such entity.
    pub(super) fn faced_entity(
        &mut self,
        source: &Source,
        faced: &Selector,
        anchor: Option<&Value>,
    ) -> Option<(i32, bool)> {
        let (id, _) = self.single(source, faced)?;
        Some((id, anchor == Some(&Value::Anchor(true))))
    }

    /// [`Self::face`] the anchor of the entity `faced`.
    pub(super) fn face_entity(&mut self, id: i32, from_eyes: bool, (faced, eyes): (i32, bool)) {
        let Some(point) = self.turned(faced).map(|faced| faced.anchor(eyes)) else {
            return;
        };
        let entity = LookedAt {
            entity_id: VarInt(faced),
            anchor: VarInt(eyes.into()),
        };
        self.face(id, from_eyes, point, Some(entity));
    }

    pub(super) fn rotate_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let argument = |wanted: &str| {
            let found = arguments.iter().find(|(name, _)| *name == wanted);
            found.map(|(_, value)| value)
        };
        let Some(Value::Selector(targets)) = argument("target") else {
            return;
        };
        let missing = || Text::translatable("argument.entity.notfound.entity");
        let Some((id, target)) = self.single(source, targets) else {
            return self.fail(source, missing(), output);
        };
        let stance = self.stance(source);
        let Stance {
            rotation: looking, ..
        } = stance;
        if let Some(&Value::Rotation([yaw, pitch])) = argument("rotation") {
            self.turn_by(id, target.rotation, looking, [pitch, yaw]);
        } else {
            match (argument("facingEntity"), argument("facingLocation")) {
                (Some(Value::Selector(faced)), _) => {
                    let anchor = argument("facingAnchor");
                    let Some(faced) = self.faced_entity(source, faced, anchor) else {
                        return self.fail(source, missing(), output);
                    };
                    self.face_entity(id, source.anchored, faced);
                }
                (_, Some(&Value::Vec3(position))) => {
                    self.face(id, source.anchored, stance.place(position), None);
                }
                _ => return,
            }
        }
        let message = Text::translatable("commands.rotate.success").arg(target.name);
        self.succeed(source, message, true, 1, output);
    }

    /// `rotate <target> <rotation>`: `asked` is the pitch and the yaw, a relative one from
    /// how the sender looks, not the target.
    #[allow(clippy::cast_possible_truncation)]
    fn turn_by(&mut self, id: i32, now: [f32; 2], sender: [f32; 2], asked: [(bool, f64); 2]) {
        // What the packet carries: the change, for a relative angle.
        let [x_rot, y_rot] = std::array::from_fn(|axis| {
            let (relative, value) = asked[axis];
            match relative {
                true => (value + f64::from(sender[axis])) as f32 - now[axis],
                false => value as f32,
            }
        });
        let [relative_x, relative_y] = asked.map(|(relative, _)| relative);
        let from = |relative: bool, angle: f32| if relative { angle } else { 0.0 };
        let pitch = (from(relative_x, now[0]) + x_rot).clamp(-90.0, 90.0);
        self.set_rotation(id, [pitch, from(relative_y, now[1]) + y_rot]);
        let packet = PlayerRotation {
            y_rot,
            relative_y,
            x_rot,
            relative_x,
        };
        self.turn_packet(id, &Clientbound::PlayerRotation(packet));
    }
}
