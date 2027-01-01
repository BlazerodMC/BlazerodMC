//! `SeedCommand`, `DefaultGameModeCommands`, `DifficultyCommand`,
//! `SetPlayerIdleTimeoutCommand`, `SaveAllCommand`, `SaveOffCommand` and `SaveOnCommand`.

use blazerod_text::{ClickEvent, Color, HoverEvent, Text};
use blazerod_world::save::{Difficulty, GameType};

use super::{ConsoleOutput, Source};
use crate::game::Game;

/// A `save-all` the server has to carry out and answer.
#[derive(Debug)]
pub struct SaveAsked {
    /// Whether the answer waits for the disk.
    pub flush: bool,
    source: Source,
}

/// `Difficulty.getDisplayName`.
fn difficulty_name(difficulty: Difficulty) -> Text {
    Text::translatable(match difficulty {
        Difficulty::Peaceful => "options.difficulty.peaceful",
        Difficulty::Easy => "options.difficulty.easy",
        Difficulty::Normal => "options.difficulty.normal",
        Difficulty::Hard => "options.difficulty.hard",
    })
}

/// `ComponentUtils.copyOnClickText`.
fn copy_on_click(value: String) -> Text {
    let mut text = Text::literal(value.clone()).color(Color::GREEN);
    let style = text.style_mut();
    style.click = Some(ClickEvent::CopyToClipboard(value.clone()));
    let hint = Text::translatable("chat.copy.click");
    style.hover = Some(HoverEvent::ShowText(Box::new(hint)));
    style.insertion = Some(value);
    Text::translatable("chat.square_brackets").arg(text)
}

impl Game {
    /// What `level.dat` keeps of what the commands change.
    pub fn level_settings(&self) -> (Difficulty, GameType) {
        (self.rules.difficulty, self.rules.game_mode)
    }

    /// The default game mode `defaultgamemode` set since the last call, which the server
    /// gives to who arrives.
    pub fn take_default_game_mode(&mut self) -> Option<GameType> {
        self.default_mode_set.take()
    }

    /// Whether the world is saved as time passes: `false` between `save-off` and `save-on`
    /// (`ServerLevel.noSave`). `save-all` and the stop save either way.
    pub fn saves_world(&self) -> bool {
        !self.saving_off
    }

    /// The `save-all` commands run since the last call, each to be answered with
    /// [`Self::save_done`].
    pub fn take_saves_asked(&mut self) -> Vec<SaveAsked> {
        std::mem::take(&mut self.saves_asked)
    }

    /// The end of `SaveAllCommand`: `saved` is false when something could not be written.
    pub fn save_done(&mut self, asked: SaveAsked, saved: bool, output: &mut ConsoleOutput) {
        if saved {
            let message = Text::translatable("commands.save.success");
            self.succeed(&asked.source, message, true, 1, output);
        } else {
            let message = Text::translatable("commands.save.failed");
            self.fail(&asked.source, message, output);
        }
    }

    pub(super) fn seed_command(&mut self, source: &Source, output: &mut ConsoleOutput) {
        let seed = copy_on_click(self.world_seed().to_string());
        let message = Text::translatable("commands.seed.success").arg(seed);
        self.succeed(source, message, false, self.world_seed() as i32, output);
    }

    pub(super) fn default_game_mode_command(
        &mut self,
        source: &Source,
        mode: GameType,
        output: &mut ConsoleOutput,
    ) {
        self.rules.game_mode = mode;
        self.default_mode_set = Some(mode);
        // `enforceGameTypeForPlayers`: how many it changes is the result.
        let mut changed = 0;
        if self.commands.forced_game_mode {
            for id in self.ids() {
                changed += i32::from(self.set_game_mode(id, mode));
            }
        }
        let name = Text::translatable(super::game_mode::long_name(mode));
        let message = Text::translatable("commands.defaultgamemode.success").arg(name);
        self.succeed(source, message, true, changed, output);
    }

    /// `difficulty`, a query without `wanted`.
    pub(super) fn difficulty_command(
        &mut self,
        source: &Source,
        wanted: Option<Difficulty>,
        output: &mut ConsoleOutput,
    ) {
        let Some(wanted) = wanted else {
            let name = difficulty_name(self.rules.difficulty);
            let message = Text::translatable("commands.difficulty.query").arg(name);
            return self.succeed(
                source,
                message,
                false,
                i32::from(self.rules.difficulty as u8),
                output,
            );
        };
        let name = difficulty_name(wanted);
        if self.rules.difficulty == wanted {
            let message = Text::translatable("commands.difficulty.failure").arg(name);
            return self.fail(source, message, output);
        }
        // `MinecraftServer.setDifficulty`.
        self.rules.difficulty = match self.rules.hardcore {
            true => Difficulty::Hard,
            false => wanted,
        };
        for level in std::iter::once(self.rank()).chain(self.other_levels()) {
            self.in_level(level, |game| {
                let mut players = std::mem::take(&mut game.players);
                for playing in players.values_mut() {
                    game.send_difficulty(playing);
                }
                game.players = players;
            });
        }
        let message = Text::translatable("commands.difficulty.success").arg(name);
        self.succeed(source, message, true, 0, output);
    }

    pub(super) fn idle_timeout_command(
        &mut self,
        source: &Source,
        minutes: i32,
        output: &mut ConsoleOutput,
    ) {
        self.rules.player_idle_timeout = minutes;
        if let Some(access) = &mut self.access {
            access.set_idle_timeout(minutes);
        }
        let message = match minutes {
            0 => Text::translatable("commands.setidletimeout.success.disabled"),
            _ => Text::translatable("commands.setidletimeout.success").arg(minutes),
        };
        self.succeed(source, message, true, minutes, output);
    }

    /// `save-off` and `save-on`, refused when that is already so (`setAutoSave`).
    pub(super) fn auto_save_command(
        &mut self,
        source: &Source,
        saves: bool,
        output: &mut ConsoleOutput,
    ) {
        if self.saves_world() == saves {
            let key = match saves {
                true => "commands.save.alreadyOn",
                false => "commands.save.alreadyOff",
            };
            return self.fail(source, Text::translatable(key), output);
        }
        self.saving_off = !saves;
        let key = match saves {
            true => "commands.save.enabled",
            false => "commands.save.disabled",
        };
        self.succeed(source, Text::translatable(key), true, 1, output);
    }

    /// `save-all [flush]`. The server saves once the command has run, then answers.
    pub(super) fn save_all_command(
        &mut self,
        source: Source,
        flush: bool,
        output: &mut ConsoleOutput,
    ) {
        let message = Text::translatable("commands.save.saving");
        self.succeed(&source, message, false, 1, output);
        self.saves_asked.push(SaveAsked { flush, source });
    }
}
