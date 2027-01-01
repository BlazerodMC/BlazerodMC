//! `SetSpawnCommand` and `SetWorldSpawnCommand`: where a player comes back, and where the world
//! begins. Only the overworld is served.

use super::admin::count;
use super::rotate::Stance;
use blazerod_protocol::BlockPos;
use blazerod_protocol::Identifier;
use blazerod_protocol::commands::EntityFlags;
use blazerod_text::Text;
use blazerod_world::save::Spawn;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Tree, Value};
use crate::game::{Game, decorated_name, travel};
use crate::respawn::RespawnPoint;

/// `Level.isInSpawnableBounds`: far beyond the height of the world.
const ACROSS: std::ops::Range<i32> = -30_000_000..30_000_000;
const HEIGHT: std::ops::Range<i32> = -20_000_000..20_000_000;

/// A block and how one looks on it (`LevelData.RespawnData`).
struct Place {
    pos: [i32; 3],
    yaw: f32,
    pitch: f32,
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let players = ArgumentType::Entity(EntityFlags {
        single: false,
        players_only: true,
    });
    let spawn_point = tree.literal(root, "spawnpoint");
    tree.require(spawn_point, 2);
    tree.executes(spawn_point, Action::SpawnPoint);
    let targets = tree.argument(spawn_point, "targets", players);
    tree.executes(targets, Action::SpawnPoint);
    let pos = tree.argument(targets, "pos", ArgumentType::BlockPos);
    tree.executes(pos, Action::SpawnPoint);
    let rotation = tree.argument(pos, "rotation", ArgumentType::Rotation);
    tree.executes(rotation, Action::SpawnPoint);
    let world_spawn = tree.literal(root, "setworldspawn");
    tree.require(world_spawn, 2);
    tree.executes(world_spawn, Action::WorldSpawn);
    let pos = tree.argument(world_spawn, "pos", ArgumentType::BlockPos);
    tree.executes(pos, Action::WorldSpawn);
    let rotation = tree.argument(pos, "rotation", ArgumentType::Rotation);
    tree.executes(rotation, Action::WorldSpawn);
}

impl Game {
    /// `spawnpoint [<targets> [<pos> [<rotation>]]]`: the sender without targets, where they
    /// stand without a position. The point holds without a bed.
    pub(super) fn spawn_point_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let targets = arguments.iter().find_map(|(_, value)| match value {
            Value::Selector(found) => Some(&**found),
            _ => None,
        });
        let players = match (
            targets,
            source.entity.filter(|&id| self.player(id).is_some()),
        ) {
            (Some(targets), _) => self.find_players(source, targets),
            (None, Some(id)) => vec![id],
            (None, None) => {
                let error = Text::translatable("permissions.requires.player");
                return self.fail(source, error, output);
            }
        };
        if players.is_empty() {
            let error = Text::translatable("argument.entity.notfound.player");
            return self.fail(source, error, output);
        }
        let place = match self.asked_place(source, arguments) {
            Ok(place) => place,
            Err(error) => return self.fail(source, error, output),
        };
        let level = self.stance(source).dimension;
        let Ok(dimension) = Identifier::parse(level) else {
            return;
        };
        let [x, y, z] = place.pos;
        let point = RespawnPoint {
            dimension,
            position: BlockPos { x, y, z },
            yaw: place.yaw,
            pitch: place.pitch,
            forced: true,
        };
        for id in &players {
            if let Some(playing) = self.player_mut(*id) {
                playing.player.respawn = Some(point.clone());
            }
        }
        let alone = match players[..] {
            [id] => self.player(id).map(decorated_name),
            _ => None,
        };
        let many = if alone.is_some() {
            "single"
        } else {
            "multiple"
        };
        let message = Text::translatable(format!("commands.spawnpoint.success.{many}"))
            .arg(x)
            .arg(y)
            .arg(z)
            .arg(place.yaw)
            .arg(place.pitch)
            .arg(level);
        let message = match alone {
            Some(name) => message.arg(name),
            None => message.arg(i32::try_from(players.len()).unwrap_or(i32::MAX)),
        };
        self.succeed(source, message, true, count(players.len()), output);
    }

    /// `setworldspawn [<pos> [<rotation>]]`: where the sender stands without a position.
    pub(super) fn world_spawn_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let place = match self.asked_place(source, arguments) {
            Ok(place) => place,
            Err(error) => return self.fail(source, error, output),
        };
        let level = self.stance(source).dimension;
        let spawn = Spawn {
            dimension: level.to_owned(),
            pos: place.pos,
            yaw: place.yaw,
            pitch: place.pitch,
        };
        // `MinecraftServer.setRespawnData`: the players are told of a change only.
        if spawn != self.rules.spawn {
            self.rules.spawn = spawn;
            self.world_spawn_moved = true;
            for (_, playing) in travel::everyone_mut(&mut self.players, &mut self.others) {
                Self::send_spawn_position(&self.rules.spawn, playing);
            }
        }
        let [x, y, z] = place.pos;
        let message = Text::translatable("commands.setworldspawn.success")
            .arg(x)
            .arg(y)
            .arg(z)
            .arg(place.yaw)
            .arg(place.pitch)
            .arg(level);
        self.succeed(source, message, true, 1, output);
    }

    /// The position and the rotation asked for: without them, the block the sender is in and
    /// no angle. The yaw is brought within a turn, the pitch within what one can look at.
    #[allow(clippy::cast_possible_truncation)]
    fn asked_place(&self, source: &Source, arguments: &[(&str, Value)]) -> Result<Place, Text> {
        let stance = self.stance(source);
        let Stance {
            position: at,
            rotation: looking,
            ..
        } = stance;
        // Saturating, as Java's cast.
        let block = |position: [f64; 3]| position.map(|c| c.floor() as i32);
        let mut pos = block(at);
        let [mut pitch, mut yaw] = [0.0_f32; 2];
        for (_, value) in arguments {
            match *value {
                Value::BlockPos(asked) => {
                    pos = block(stance.place(asked));
                    let [x, y, z] = pos;
                    if !HEIGHT.contains(&y) || !ACROSS.contains(&x) || !ACROSS.contains(&z) {
                        return Err(Text::translatable("argument.pos.outofbounds"));
                    }
                }
                // Yaw then pitch, each from how the sender looks if relative.
                Value::Rotation([turned, raised]) => {
                    let angle = |(relative, value): (bool, f64), from: f32| {
                        if relative {
                            (value + f64::from(from)) as f32
                        } else {
                            value as f32
                        }
                    };
                    yaw = angle(turned, looking[1]);
                    pitch = angle(raised, looking[0]);
                }
                _ => {}
            }
        }
        // A number too long to hold is infinite: no angle, which a save would refuse.
        let yaw = if yaw.is_finite() {
            crate::game::wrap_degrees(yaw)
        } else {
            0.0
        };
        let pitch = pitch.clamp(-90.0, 90.0);
        Ok(Place { pos, yaw, pitch })
    }
}

#[cfg(test)]
mod tests;
