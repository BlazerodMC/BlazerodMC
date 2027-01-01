//! `GameModeCommand` and `ServerPlayer.setGameMode`.

use blazerod_protocol::play::clientbound::{self as packets, GameEventKind};
use blazerod_protocol::play::entity::{PlayerInfoUpdate, player_info};
use blazerod_text::Text;
use blazerod_world::save::GameType;

use super::{ConsoleOutput, Source};
use crate::command::Selector;
use crate::game::movement::View;
use crate::game::{Clientbound, Game, decorated_name, encoded};

/// `GameType.getLongDisplayName`.
pub(super) fn long_name(mode: GameType) -> &'static str {
    match mode {
        GameType::Survival => "gameMode.survival",
        GameType::Creative => "gameMode.creative",
        GameType::Adventure => "gameMode.adventure",
        GameType::Spectator => "gameMode.spectator",
    }
}

impl Game {
    /// `gamemode <gamemode> [<target>]`: the sender's own without a target.
    pub(super) fn game_mode_command(
        &mut self,
        source: &Source,
        mode: GameType,
        target: Option<&Selector>,
        output: &mut ConsoleOutput,
    ) {
        let (targets, missing) = match target {
            // `getPlayerOrException`.
            None => (
                source
                    .entity
                    .filter(|id| self.players.contains_key(id))
                    .into_iter()
                    .collect(),
                "permissions.requires.player",
            ),
            Some(target) => (
                self.find_players(source, target),
                "argument.entity.notfound.player",
            ),
        };
        if targets.is_empty() {
            return self.fail(source, Text::translatable(missing), output);
        }
        // None changed is no failure: it gives back 0.
        let mut changed = 0;
        output.result = Some(changed);
        for id in targets {
            if self.set_game_mode(id, mode) {
                changed += 1;
                self.log_game_mode(source, id, mode, output);
                output.result = Some(changed);
            }
        }
    }

    /// `logGamemodeChange`.
    fn log_game_mode(
        &mut self,
        source: &Source,
        id: i32,
        mode: GameType,
        output: &mut ConsoleOutput,
    ) {
        let name = Text::translatable(long_name(mode));
        let message = if source.entity == Some(id) {
            Text::translatable("commands.gamemode.success.self").arg(name)
        } else {
            let Some(target) = self.players.get(&id).map(decorated_name) else {
                return;
            };
            self.tell(
                id,
                &Text::translatable("gameMode.changed").arg(name.clone()),
            );
            Text::translatable("commands.gamemode.success.other")
                .arg(target)
                .arg(name)
        };
        self.reply(source, &message, output);
        if source.informs_admins {
            self.inform_ops(source, message, output);
        }
    }

    /// `ServerPlayer.setGameMode`: false when the player already has this mode.
    pub(super) fn set_game_mode(&mut self, id: i32, mode: GameType) -> bool {
        // `defaultgamemode` with a forced mode reaches every dimension.
        if let Some(there) = self.elsewhere(id) {
            let set = self.in_level(there, |game| game.set_game_mode(id, mode));
            return set.unwrap_or_default();
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let current = playing.player.game_mode;
        if current == mode {
            return false;
        }
        playing.player.previous_game_mode = Some(current);
        playing.player.game_mode = mode;
        playing.player.abilities.apply(mode);
        if mode == GameType::Spectator {
            playing.stop_using();
        }
        if mode == GameType::Creative {
            playing.damage.forget();
        }
        // `isInRangeOfGround`: one who flies within a block of the ground lands. Only
        // creative mode keeps a flight which could.
        if playing.player.abilities.flying && mode != GameType::Spectator {
            let view = View::new(&self.chunks);
            let (mover, bounds) = (playing.mover(), playing.bounds());
            if !self.collider.touches(&view, mover, bounds) {
                let down = [0.0, -1.0, 0.0];
                let fall = self
                    .collider
                    .movement(&view, mover, bounds, down, false, 0.0);
                playing.player.abilities.flying = fall.movement[1] <= -1.0;
            }
        }
        playing.show_effects();
        playing.send_abilities();
        let info = playing.info();
        let update = encoded(&Clientbound::PlayerInfoUpdate(PlayerInfoUpdate {
            actions: player_info::UPDATE_GAME_MODE,
            players: vec![info],
        }));
        if let Ok(update) = update {
            self.broadcast(&update);
        }
        if let Some(playing) = self.players.get_mut(&id) {
            playing.send(&Clientbound::GameEvent(packets::GameEvent {
                event: GameEventKind::ChangeGameMode,
                param: f32::from(mode as u8),
            }));
            // Sent twice by vanilla.
            playing.send_abilities();
        }
        true
    }
}
