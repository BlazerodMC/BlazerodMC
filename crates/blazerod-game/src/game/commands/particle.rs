//! `ParticleCommand`: particles shown to the viewers close enough to see them.

use blazerod_data::ParticleType;
use blazerod_protocol::VarInt;
use blazerod_protocol::commands::{Bounds, EntityFlags};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::LevelParticles;
use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Tree, Value};
use crate::game::{Game, encoded};

/// How near a player must be to be shown particles, and with `force`.
const SEEN: f64 = 32.0;
const FORCED: f64 = 512.0;

/// `particle <name> [<pos> [<delta> <speed> <count> [force|normal [<viewers>]]]]`.
pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let particle = tree.literal(root, "particle");
    tree.require(particle, 2);
    let name = tree.argument(particle, "name", ArgumentType::Particle);
    let shown = Action::Particle { force: false };
    tree.executes(name, shown);
    let pos = tree.argument(name, "pos", ArgumentType::Vec3);
    tree.executes(pos, shown);
    let delta = tree.argument(pos, "delta", ArgumentType::Offset);
    let speed = ArgumentType::Float(Bounds {
        min: Some(0.0),
        max: None,
    });
    let speed = tree.argument(delta, "speed", speed);
    let count = ArgumentType::Integer(Bounds {
        min: Some(0),
        max: None,
    });
    let count = tree.argument(speed, "count", count);
    tree.executes(count, shown);
    for (word, force) in [("force", true), ("normal", false)] {
        let action = Action::Particle { force };
        let literal = tree.literal(count, word);
        tree.executes(literal, action);
        let players = ArgumentType::Entity(EntityFlags {
            single: false,
            players_only: true,
        });
        let viewers = tree.argument(literal, "viewers", players);
        tree.executes(viewers, action);
    }
}

impl Game {
    pub(super) fn particle_command(
        &mut self,
        source: &Source,
        force: bool,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (mut particle, mut pos, mut delta) = (None, None, None);
        let (mut speed, mut count, mut viewers) = (0.0, 0, None);
        for (name, value) in arguments {
            match (*name, value) {
                (_, Value::Particle(found)) => particle = Some(found),
                ("pos", Value::Vec3(found)) => pos = Some(*found),
                ("delta", Value::Vec3(found)) => delta = Some(*found),
                (_, &Value::Float(found)) => speed = found,
                (_, &Value::Integer(found)) => count = found,
                (_, Value::Selector(found)) => viewers = Some(found),
                _ => {}
            }
        }
        let Some(particle) = particle else {
            return;
        };
        let players = match viewers {
            Some(viewers) => {
                let found = self.find_players(source, viewers);
                if found.is_empty() {
                    let error = Text::translatable("argument.entity.notfound.player");
                    return self.fail(source, error, output);
                }
                found
            }
            None => self.players.keys().copied().collect(),
        };
        let sender = source.player.and_then(|id| self.players.get(&id));
        let at = sender.map_or_else(
            || self.rules.spawn.pos.map(f64::from),
            |playing| playing.player.position,
        );
        let turned = sender.map_or([0.0; 2], |playing| {
            [playing.player.pitch, playing.player.yaw]
        });
        let pos = pos.map_or(at, |pos| pos.place(at, turned));
        // Coordinates as those of a position: `~` adds where the source stands.
        let delta = delta.map_or([0.0; 3], |delta| delta.place(at, turned));
        let [x_dist, y_dist, z_dist] = delta.map(|d| d as f32);
        let kind = usize::try_from(particle.kind).ok();
        let name = kind.and_then(|at| ParticleType::REGISTRY.entries.get(at));
        let Some(&name) = name else {
            return;
        };
        let packet = Clientbound::LevelParticles(LevelParticles {
            particle: particle.as_ref().clone(),
            override_limiter: force,
            always_show: false,
            x: pos[0],
            y: pos[1],
            z: pos[2],
            x_dist,
            y_dist,
            z_dist,
            x_speed: speed,
            y_speed: speed,
            z_speed: speed,
            count: VarInt(count),
            randomization: VarInt(0),
        });
        let shown = self.show_particles(&packet, pos, force, players);
        if shown == 0 {
            let error = Text::translatable("commands.particle.failed");
            return self.fail(source, error, output);
        }
        let message = Text::translatable("commands.particle.success").arg(name);
        self.succeed(source, message, true, output);
    }

    /// `sendParticles`: `packet` to those of `players` near enough `pos`, and how many.
    pub(in crate::game) fn show_particles(
        &mut self,
        packet: &Clientbound<'_>,
        pos: [f64; 3],
        force: bool,
        players: Vec<i32>,
    ) -> usize {
        // Written once, however many see it.
        let Ok(out) = encoded(packet) else {
            return 0;
        };
        let range = if force { FORCED } else { SEEN };
        let mut shown = 0;
        for id in players {
            let Some(playing) = self.players.get_mut(&id) else {
                continue;
            };
            // From the middle of the block the player is in.
            let from = playing.player.position;
            let squared: f64 = (0..3)
                .map(|a| (from[a].floor() + 0.5 - pos[a]).powi(2))
                .sum();
            if squared < range * range {
                playing.out.push(out.clone());
                shown += 1;
            }
        }
        shown
    }
}

#[cfg(test)]
mod tests;
