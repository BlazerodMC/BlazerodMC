//! `PlaySoundCommand` and `StopSoundCommand`.

use super::admin::count;
use super::rotate::Stance;
use blazerod_protocol::commands::{Bounds, EntityFlags};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{Sound, SoundHolder, StopSound};
use blazerod_protocol::{Identifier, VarInt};
use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Selector, Tree, Value, Vec3};
use crate::game::{Game, Out, decorated_name, encoded};

/// `SoundSource`, in the order of its ids.
const SOURCES: [&str; 11] = [
    "master", "music", "record", "weather", "block", "hostile", "neutral", "player", "ambient",
    "voice", "ui",
];

fn players() -> ArgumentType {
    ArgumentType::Entity(EntityFlags {
        single: false,
        players_only: true,
    })
}

fn float(min: f32, max: Option<f32>) -> ArgumentType {
    ArgumentType::Float(Bounds {
        min: Some(min),
        max,
    })
}

/// `playsound <sound> [<source> [<targets> [<pos> [<volume> [<pitch> [<minVolume>]]]]]]`.
pub(super) fn register_play(tree: &mut Tree<Action>, root: usize) {
    let play = tree.literal(root, "playsound");
    tree.require(play, 2);
    let sound = tree.argument(play, "sound", ArgumentType::Sound);
    // Alone, a sound is heard by who asks, as `master`.
    tree.executes(sound, Action::PlaySound(0));
    for (id, name) in SOURCES.into_iter().enumerate() {
        let action = Action::PlaySound(id);
        let source = tree.literal(sound, name);
        tree.executes(source, action);
        let mut node = tree.argument(source, "targets", players());
        tree.executes(node, action);
        for (name, kind) in [
            ("pos", ArgumentType::Vec3),
            ("volume", float(0.0, None)),
            ("pitch", float(0.0, Some(2.0))),
            ("minVolume", float(0.0, Some(1.0))),
        ] {
            node = tree.argument(node, name, kind);
            tree.executes(node, action);
        }
    }
}

/// `stopsound <targets> [*|<source> [<sound>]]`.
pub(super) fn register_stop(tree: &mut Tree<Action>, root: usize) {
    let stop = tree.literal(root, "stopsound");
    tree.require(stop, 2);
    let targets = tree.argument(stop, "targets", players());
    tree.executes(targets, Action::StopSound(None));
    let any = tree.literal(targets, "*");
    let sound = tree.argument(any, "sound", ArgumentType::Sound);
    tree.executes(sound, Action::StopSound(None));
    for (id, name) in SOURCES.into_iter().enumerate() {
        let source = tree.literal(targets, name);
        tree.executes(source, Action::StopSound(Some(id)));
        let sound = tree.argument(source, "sound", ArgumentType::Sound);
        tree.executes(sound, Action::StopSound(Some(id)));
    }
}

/// What a line of either command says.
struct Asked<'a> {
    targets: Option<&'a Selector>,
    sound: Option<Identifier>,
    pos: Option<Vec3>,
    volume: f32,
    pitch: f32,
    min_volume: f32,
}

fn asked<'a>(arguments: &'a [(&str, Value)]) -> Asked<'a> {
    let mut asked = Asked {
        targets: None,
        sound: None,
        pos: None,
        volume: 1.0,
        pitch: 1.0,
        min_volume: 0.0,
    };
    for (name, value) in arguments {
        match (*name, value) {
            (_, Value::Selector(found)) => asked.targets = Some(found),
            (_, Value::String(found)) => asked.sound = Identifier::parse(found).ok(),
            (_, Value::Vec3(found)) => asked.pos = Some(*found),
            ("volume", &Value::Float(found)) => asked.volume = found,
            ("pitch", &Value::Float(found)) => asked.pitch = found,
            ("minVolume", &Value::Float(found)) => asked.min_volume = found,
            _ => {}
        }
    }
    asked
}

impl Game {
    /// Plays a sound of the source `heard` to the targets near enough, or faintly from their side
    /// to those too far when there is a least volume.
    pub(super) fn play_sound_command(
        &mut self,
        source: &Source,
        heard: usize,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let asked = asked(arguments);
        let Some(name) = asked.sound else {
            return;
        };
        let players = match asked.targets {
            Some(targets) => {
                let found = self.find_players(source, targets);
                if found.is_empty() {
                    let error = Text::translatable("argument.entity.notfound.player");
                    return self.fail(source, error, output);
                }
                found
            }
            None => source
                .entity
                .filter(|id| self.players.contains_key(id))
                .into_iter()
                .collect(),
        };
        let Stance {
            position: at,
            rotation: turned,
            ..
        } = self.stance(source);
        let at = asked.pos.map_or(at, |pos| pos.place(at, turned));
        let range = f64::from(if asked.volume > 1.0 {
            16.0 * asked.volume
        } else {
            16.0
        });
        // Picks the variant: the same one for all.
        let seed = (self.time as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) as i64;
        let packet = |from: [f64; 3], volume: f32| {
            let [x, y, z] = from.map(|c| (c * 8.0) as i32);
            encoded(&Clientbound::Sound(Sound {
                sound: SoundHolder::Named(name.clone(), None),
                source: VarInt(heard as i32),
                x,
                y,
                z,
                volume,
                pitch: asked.pitch,
                seed,
            }))
        };
        // Written once for those in range, however many they are.
        let mut near: Option<Out> = None;
        let mut told = Vec::new();
        for id in players {
            let Some(playing) = self.players.get_mut(&id) else {
                continue;
            };
            let listener = playing.player.position;
            let away: [f64; 3] = std::array::from_fn(|axis| at[axis] - listener[axis]);
            let squared: f64 = away.iter().map(|d| d * d).sum();
            let out = if squared <= range * range {
                if near.is_none() {
                    near = packet(at, asked.volume).ok();
                }
                near.clone()
            } else if asked.min_volume > 0.0 {
                let distance = squared.sqrt();
                let from = std::array::from_fn(|axis| listener[axis] + away[axis] / distance * 2.0);
                packet(from, asked.min_volume).ok()
            } else {
                None
            };
            if let Some(out) = out {
                playing.out.push(out);
                told.push(decorated_name(playing));
            }
        }
        // `Component.translationArg`.
        let name = Text::literal(name.as_str().to_owned());
        let reached = count(told.len());
        let message = match told.len() {
            0 => {
                let error = Text::translatable("commands.playsound.failed");
                return self.fail(source, error, output);
            }
            1 => Text::translatable("commands.playsound.success.single")
                .arg(name)
                .arg(told.remove(0)),
            count => Text::translatable("commands.playsound.success.multiple")
                .arg(name)
                .arg(i32::try_from(count).unwrap_or(i32::MAX)),
        };
        self.succeed(source, message, true, reached, output);
    }

    /// Stops the sounds of the source `heard` and of the name asked, each any when not given.
    pub(super) fn stop_sound_command(
        &mut self,
        source: &Source,
        heard: Option<usize>,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let asked = asked(arguments);
        let Some(targets) = asked.targets else {
            return;
        };
        let players = self.find_players(source, targets);
        if players.is_empty() {
            let error = Text::translatable("argument.entity.notfound.player");
            return self.fail(source, error, output);
        }
        let Ok(out) = encoded(&Clientbound::StopSound(StopSound {
            source: heard.map(|id| VarInt(id as i32)),
            name: asked.sound.clone(),
        })) else {
            return;
        };
        let reached = count(players.len());
        for id in players {
            if let Some(playing) = self.players.get_mut(&id) {
                playing.out.push(out.clone());
            }
        }
        let name = asked
            .sound
            .map(|name| Text::literal(name.as_str().to_owned()));
        let kind = heard.and_then(|id| SOURCES.get(id)).copied();
        let message = match (kind, name) {
            (Some(kind), Some(name)) => {
                Text::translatable("commands.stopsound.success.source.sound")
                    .arg(name)
                    .arg(Text::literal(kind))
            }
            (Some(kind), None) => {
                Text::translatable("commands.stopsound.success.source.any").arg(Text::literal(kind))
            }
            (None, Some(name)) => {
                Text::translatable("commands.stopsound.success.sourceless.sound").arg(name)
            }
            (None, None) => Text::translatable("commands.stopsound.success.sourceless.any"),
        };
        self.succeed(source, message, true, reached, output);
    }
}

#[cfg(test)]
mod tests;
