//! The commands of the console and of the players: `Commands.performCommand` over the engine
//! of [`crate::command`], with `ban`, `ban-ip`, `banlist`, `clear`, `clone`, `defaultgamemode`,
//! `deop`, `difficulty`, `effect`, `enchant`, `experience`, `fill`, `gamemode`, `give`,
//! `help`, `kick`, `kill`, `list`, `me`, `msg`, `op`, `pardon`, `pardon-ip`, `random`, `rotate`,
//! `say`, `setblock`, `setworldspawn`, `spawnpoint`, `stop`, `summon`, `teleport`, `tp`, `whitelist`, `seed`, `save-all`, `save-off`,
//! `save-on`, `setidletimeout`, `time` and `xp`.
//! Vanilla's execution queue is not needed until a command forks.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use blazerod_data::synced::CHAT_TYPE;
use blazerod_protocol::commands::Bounds;
use blazerod_protocol::commands::{Commands, EntityFlags};
use blazerod_protocol::common::serverbound::ChatVisibility;
use blazerod_protocol::play::clientbound::{
    CommandSuggestions, DisguisedChat, LowDiskSpaceWarning, Suggestion,
};
use blazerod_protocol::{List, McString, VarInt};
use blazerod_text::{Arg, Color, Text};
use blazerod_world::save::{Difficulty, hyphenated};

use super::chat::{Bound, SignedChat, not_secure, readers};
use super::travel;
use super::{Clientbound, Error, Game, Out, Playing, decorated_name, encoded, system_chat};
use crate::command::{ArgumentType, Offer, Selector, Stage, SyntaxError, Tree, Value};
use admin::{Bans, Whitelist};

mod admin;
mod advancement;
mod attribute;
mod clear;
mod clone;
mod damage;
mod data;
mod effect;
#[cfg(test)]
mod elsewhere_tests;
mod enchant;
mod execute;
mod experience;
mod fill;
pub(crate) mod forceload;
#[cfg(test)]
mod forceload_tests;
mod game_mode;
mod gamerule;
mod give;
pub(super) mod kill;
mod locate;
mod particle;
mod random;
mod recipe;
mod rotate;
pub(super) mod scoreboard;
mod selector;
mod setblock;
mod settings;
mod sound;
mod spawn;
mod summon;
mod tag;
mod teleport;
mod tick;
#[cfg(test)]
mod tick_tests;
mod time;
mod title;
mod trigger;
mod weather;
mod world_border;

pub(super) use locate::Locating;
pub use locate::{Answer, LocateJob, Wanted};
pub use settings::SaveAsked;

/// The chat types of the messages of commands.
const SAY: &str = "minecraft:say_command";
const EMOTE: &str = "minecraft:emote_command";
const MSG_INCOMING: &str = "minecraft:msg_command_incoming";
const MSG_OUTGOING: &str = "minecraft:msg_command_outgoing";

/// The console is an operator of the highest level.
const CONSOLE_LEVEL: u8 = 4;
/// `ServerCommandSuggestionsProvider.MAX_COMMAND_SUGGESTIONS`.
const MAX_SUGGESTIONS: usize = 1000;
/// `TickThrottler` of `commandSpamThrottler`: what a command adds.
const SPAM_STEP: u32 = 20;

/// What the server decides about commands and chat.
#[derive(Debug)]
pub struct CommandRules {
    /// The level of each operator (`ops.json`).
    pub operators: HashMap<u128, u8>,
    /// `command-spam-threshold-seconds`, 0 or less for no limit.
    pub spam_threshold_seconds: i32,
    /// `chat-spam-threshold-seconds`, likewise.
    pub chat_spam_threshold_seconds: i32,
    /// `enforceSecureProfile`: online mode with `enforce-secure-profile`.
    pub enforces_secure_profile: bool,
    /// `force-gamemode`: `defaultgamemode` changes the mode of who plays too.
    pub forced_game_mode: bool,
    /// Whether the keys of Mojang's services are known, without which no profile key can
    /// be checked, and none is required. Shared with what reads them, which may succeed
    /// at any time.
    pub profile_keys_known: Arc<AtomicBool>,
}

impl Default for CommandRules {
    fn default() -> Self {
        Self {
            operators: HashMap::new(),
            spam_threshold_seconds: 10,
            chat_spam_threshold_seconds: 10,
            enforces_secure_profile: false,
            forced_game_mode: false,
            profile_keys_known: Arc::default(),
        }
    }
}

impl CommandRules {
    pub(super) fn level(&self, uuid: u128) -> u8 {
        self.operators.get(&uuid).map_or(0, |&level| level.min(4))
    }
}

/// Who runs a command.
#[derive(Debug, Clone)]
struct Source {
    level: u8,
    /// The player who sent the command, who is told what comes of it: `None` for the console.
    player: Option<i32>,
    /// `getEntity`: who it runs as, which `execute as` changes.
    entity: Option<i32>,
    /// `getDisplayName`.
    name: Text,
    /// `shouldInformAdmins`.
    informs_admins: bool,
    /// Where it runs from when that is not where the sender is: the middle of a sign, or
    /// what `execute` made of it.
    at: Option<[f64; 3]>,
    /// The pitch and yaw it runs with, when `at` is given.
    looking: [f32; 2],
    /// `execute anchored eyes`.
    anchored: bool,
    /// A step of `execute` forked: errors are told to nobody.
    forked: bool,
    /// Told nothing of what comes of it (`CommandSource.NULL`).
    muted: bool,
    /// Came in `chat_command_signed`.
    signed: bool,
    /// Its signed argument, verified.
    chat: Option<SignedChat>,
    /// Where `execute store` puts what comes of the command.
    stores: Vec<Arc<execute::Store>>,
    /// The dimension its place is in: the two change together, and a command runs there.
    dimension: usize,
}

#[derive(Debug, Clone, Copy)]
enum Action {
    Clear,
    Effect(effect::Effect),
    Execute(execute::Step),
    Experience(experience::Asked),
    Scoreboard(scoreboard::Asked),
    Trigger(trigger::Asked),
    Fill(fill::Mode),
    Clone(clone::Copying),
    Enchant,
    Damage,
    DataGet,
    DataChange(data::Change),
    Tag(tag::Asked),
    Attribute(attribute::Asked),
    Tellraw,
    Particle {
        force: bool,
    },
    PlaySound(usize),
    StopSound(Option<usize>),
    Title(title::Part),
    GameMode,
    GameRule(&'static str),
    Give,
    Help,
    HelpOn,
    Kill,
    List,
    ListUuids,
    Me,
    Locate,
    Forceload(forceload::Forceload),
    Tick(tick::Tick),
    Msg,
    Random(random::Random),
    Advancement {
        grant: bool,
        mode: advancement::Mode,
    },
    Recipe {
        give: bool,
    },
    Rotate,
    Say,
    SetBlock(setblock::Mode),
    SpawnPoint,
    WorldSpawn,
    Stop,
    Summon,
    Teleport,
    /// `op`, `deop`, `whitelist add`, `whitelist remove` and `pardon`.
    Change(Offer),
    Kick,
    Ban,
    BanIp,
    BanList(Bans),
    PardonIp,
    Whitelist(Whitelist),
    DefaultGameMode,
    Difficulty(Option<Difficulty>),
    Seed,
    SaveAll(bool),
    /// `save-on` and `save-off`: whether the world is to be saved.
    AutoSave(bool),
    IdleTimeout,
    Time(time::Time),
    Weather(weather::Weather),
    WorldBorder(world_border::Change),
}

/// In the order of `Commands`: it is the one `help` shows.
static TREE: LazyLock<Tree<Action>> = LazyLock::new(|| {
    let mut tree = Tree::default();
    let root = Tree::<Action>::ROOT;
    advancement::register(&mut tree, root);
    attribute::register(&mut tree, root);
    execute::register(&mut tree, root);
    clear::register(&mut tree, root);
    clone::register(&mut tree, root);
    damage::register(&mut tree, root);
    data::register(&mut tree, root);
    let default_mode = tree.literal(root, "defaultgamemode");
    tree.require(default_mode, 2);
    let mode = tree.argument(default_mode, "gamemode", ArgumentType::GameMode);
    tree.executes(mode, Action::DefaultGameMode);
    let difficulty = tree.literal(root, "difficulty");
    for (name, value) in [
        ("peaceful", Difficulty::Peaceful),
        ("easy", Difficulty::Easy),
        ("normal", Difficulty::Normal),
        ("hard", Difficulty::Hard),
    ] {
        let literal = tree.literal(difficulty, name);
        tree.executes(literal, Action::Difficulty(Some(value)));
    }
    tree.require(difficulty, 2);
    tree.executes(difficulty, Action::Difficulty(None));
    effect::register(&mut tree, root);
    let me = tree.literal(root, "me");
    let action = tree.argument(me, "action", ArgumentType::Message);
    tree.executes(action, Action::Me);
    enchant::register(&mut tree, root);
    experience::register(&mut tree, root);
    fill::register(&mut tree, root);
    forceload::register(&mut tree, root);
    let gamemode = tree.literal(root, "gamemode");
    tree.require(gamemode, 2);
    let mode = tree.argument(gamemode, "gamemode", ArgumentType::GameMode);
    tree.executes(mode, Action::GameMode);
    let players = ArgumentType::Entity(EntityFlags {
        single: false,
        players_only: true,
    });
    let target = tree.argument(mode, "target", players);
    tree.executes(target, Action::GameMode);
    gamerule::register(&mut tree, root);
    let give = tree.literal(root, "give");
    tree.require(give, 2);
    let players = ArgumentType::Entity(EntityFlags {
        single: false,
        players_only: true,
    });
    let receivers = tree.argument(give, "targets", players);
    let item = tree.argument(receivers, "item", ArgumentType::Item);
    tree.executes(item, Action::Give);
    let at_least_one = Bounds {
        min: Some(1),
        max: None,
    };
    let count = tree.argument(item, "count", ArgumentType::Integer(at_least_one));
    tree.executes(count, Action::Give);
    let help = tree.literal(root, "help");
    tree.executes(help, Action::Help);
    let command = tree.argument(help, "command", ArgumentType::GreedyString);
    tree.executes(command, Action::HelpOn);
    let kick = tree.literal(root, "kick");
    tree.require(kick, 3);
    let targets = tree.argument(kick, "targets", players);
    tree.executes(targets, Action::Kick);
    let reason = tree.argument(targets, "reason", ArgumentType::Message);
    tree.executes(reason, Action::Kick);
    let kill = tree.literal(root, "kill");
    tree.require(kill, 2);
    tree.executes(kill, Action::Kill);
    let entities = ArgumentType::Entity(EntityFlags {
        single: false,
        players_only: false,
    });
    let victims = tree.argument(kill, "targets", entities);
    tree.executes(victims, Action::Kill);
    let list = tree.literal(root, "list");
    tree.executes(list, Action::List);
    let uuids = tree.literal(list, "uuids");
    tree.executes(uuids, Action::ListUuids);
    locate::register(&mut tree, root);
    let msg = tree.literal(root, "msg");
    let targets = tree.argument(msg, "targets", players);
    let message = tree.argument(targets, "message", ArgumentType::Message);
    tree.executes(message, Action::Msg);
    for alias in ["tell", "w"] {
        let alias = tree.literal(root, alias);
        tree.redirect(alias, msg, None);
    }
    particle::register(&mut tree, root);
    sound::register_play(&mut tree, root);
    random::register(&mut tree, root);
    recipe::register(&mut tree, root);
    rotate::register(&mut tree, root);
    let say = tree.literal(root, "say");
    tree.require(say, 2);
    let message = tree.argument(say, "message", ArgumentType::Message);
    tree.executes(message, Action::Say);
    scoreboard::register(&mut tree, root);
    let seed = tree.literal(root, "seed");
    tree.require(seed, 2);
    tree.executes(seed, Action::Seed);
    setblock::register(&mut tree, root);
    spawn::register(&mut tree, root);
    sound::register_stop(&mut tree, root);
    summon::register(&mut tree, root);
    tag::register(&mut tree, root);
    teleport::register(&mut tree, root);
    title::register_tellraw(&mut tree, root);
    tick::register(&mut tree, root);
    time::register(&mut tree, root);
    title::register(&mut tree, root);
    trigger::register(&mut tree, root);
    weather::register(&mut tree, root);
    world_border::register(&mut tree, root);
    let ban_ip = tree.literal(root, "ban-ip");
    tree.require(ban_ip, 3);
    // Not vanilla's `word`, which stops at the `:` of an IPv6 address: this one, on both
    // sides, reads up to the next space.
    let address = ArgumentType::GameProfile(Offer::Online);
    let target = tree.argument(ban_ip, "target", address);
    tree.executes(target, Action::BanIp);
    let reason = tree.argument(target, "reason", ArgumentType::Message);
    tree.executes(reason, Action::BanIp);
    let banlist = tree.literal(root, "banlist");
    tree.require(banlist, 3);
    tree.executes(banlist, Action::BanList(Bans::All));
    for (name, shown) in [("ips", Bans::Ips), ("players", Bans::Players)] {
        let literal = tree.literal(banlist, name);
        tree.executes(literal, Action::BanList(shown));
    }
    let ban = tree.literal(root, "ban");
    tree.require(ban, 3);
    let targets = tree.argument(ban, "targets", ArgumentType::GameProfile(Offer::Online));
    tree.executes(targets, Action::Ban);
    let reason = tree.argument(targets, "reason", ArgumentType::Message);
    tree.executes(reason, Action::Ban);
    for (name, offer) in [("deop", Offer::Ops), ("op", Offer::NonOps)] {
        let command = tree.literal(root, name);
        tree.require(command, 3);
        let targets = tree.argument(command, "targets", ArgumentType::GameProfile(offer));
        tree.executes(targets, Action::Change(offer));
    }
    let pardon = tree.literal(root, "pardon");
    tree.require(pardon, 3);
    let banned = ArgumentType::GameProfile(Offer::Banned);
    let targets = tree.argument(pardon, "targets", banned);
    tree.executes(targets, Action::Change(Offer::Banned));
    let pardon_ip = tree.literal(root, "pardon-ip");
    tree.require(pardon_ip, 3);
    let banned = ArgumentType::GameProfile(Offer::BannedIps);
    let target = tree.argument(pardon_ip, "target", banned);
    tree.executes(target, Action::PardonIp);
    let save_all = tree.literal(root, "save-all");
    tree.require(save_all, 4);
    tree.executes(save_all, Action::SaveAll(false));
    let flush = tree.literal(save_all, "flush");
    tree.executes(flush, Action::SaveAll(true));
    for (name, saves) in [("save-off", false), ("save-on", true)] {
        let command = tree.literal(root, name);
        tree.require(command, 4);
        tree.executes(command, Action::AutoSave(saves));
    }
    let idle = tree.literal(root, "setidletimeout");
    tree.require(idle, 3);
    let none = Bounds {
        min: Some(0),
        max: None,
    };
    let minutes = tree.argument(idle, "minutes", ArgumentType::Integer(none));
    tree.executes(minutes, Action::IdleTimeout);
    let stop = tree.literal(root, "stop");
    tree.require(stop, 4);
    tree.executes(stop, Action::Stop);
    let whitelist = tree.literal(root, "whitelist");
    tree.require(whitelist, 3);
    for (name, action) in [
        ("on", Whitelist::On),
        ("off", Whitelist::Off),
        ("list", Whitelist::List),
    ] {
        let literal = tree.literal(whitelist, name);
        tree.executes(literal, Action::Whitelist(action));
    }
    for (name, offer) in [("add", Offer::Unlisted), ("remove", Offer::Listed)] {
        let literal = tree.literal(whitelist, name);
        let targets = tree.argument(literal, "targets", ArgumentType::GameProfile(offer));
        tree.executes(targets, Action::Change(offer));
    }
    let reload = tree.literal(whitelist, "reload");
    tree.executes(reload, Action::Whitelist(Whitelist::Reload));
    tree
});

/// What a console command leaves to the server.
#[derive(Debug, Default)]
pub struct ConsoleOutput {
    /// Lines to log, in order.
    pub lines: Vec<String>,
    pub stop: bool,
    /// With RCON, what is sent back instead of logged (`RconConsoleSource`).
    pub reply: Option<String>,
    /// The answer of the console or of RCON comes later: the number of the
    /// [`LocateJob`] it waits for.
    pub later: Option<u64>,
    /// The number the last command which ran gave back, `None` when it failed, and until
    /// a `locate` has found.
    pub result: Option<i32>,
}

impl ConsoleOutput {
    /// `CommandSource.sendSystemMessage`, of the console or of RCON.
    fn system(&mut self, message: &Text) {
        match &mut self.reply {
            Some(reply) => reply.push_str(&message.plain()),
            None => self.lines.push(format!("System chat: {}", message.plain())),
        }
    }
}

/// `SignableCommand.of`: the argument of `command` a client signs, and its name. Parsed
/// with every permission: a player without it gets no further than the tick's parser.
pub fn signable_argument(command: &str) -> Option<(&'static str, String)> {
    let parsed = TREE.parse(command, 0, 4);
    let stages = parsed.stages().ok()?;
    let stage = stages.last()?;
    let name = match stage.command {
        Some(Action::Say | Action::Msg) => "message",
        Some(Action::Me) => "action",
        Some(Action::Kick | Action::Ban | Action::BanIp) if stage.arguments.len() > 1 => "reason",
        _ => return None,
    };
    match stage.arguments.last() {
        Some((_, Value::String(text))) => Some((name, text.clone())),
        _ => None,
    }
}

/// The tree a client of this level is sent.
pub(super) fn tree_packet(level: u8) -> Commands<'static> {
    TREE.packet(level)
}

impl Game {
    pub fn follow_profile_keys(&mut self, known: Arc<AtomicBool>) {
        self.commands.profile_keys_known = known;
    }

    /// `DedicatedServer.enforceSecureProfile`: `enforce-secure-profile` with `online-mode`
    /// (both in the rules), and the keys of the services.
    pub fn enforces_secure_profile(&self) -> bool {
        let known = self.commands.profile_keys_known.load(Ordering::Acquire);
        self.commands.enforces_secure_profile && known
    }

    pub fn set_command_rules(&mut self, rules: CommandRules) {
        self.commands = rules;
    }

    /// `DedicatedServer.sendLowDiskSpaceWarning`: to the administrators (level 3).
    pub fn warn_low_disk_space(&mut self) {
        for (_, playing) in travel::everyone_mut(&mut self.players, &mut self.others) {
            if self.commands.level(playing.uuid) >= 3 {
                playing.send(&Clientbound::LowDiskSpaceWarning(LowDiskSpaceWarning {}));
            }
        }
    }

    /// Whether a player ran `/stop` since the last call.
    pub fn take_stop_request(&mut self) -> bool {
        std::mem::take(&mut self.stop_requested)
    }

    /// Runs a line typed in the console; `inform_ops` is `broadcast-console-to-ops`.
    pub fn run_console(&mut self, line: &str, inform_ops: bool) -> ConsoleOutput {
        let command = line.strip_prefix('/').unwrap_or(line);
        let source = self.console_source(inform_ops);
        let mut output = ConsoleOutput::default();
        self.run(&source, command, &mut output);
        self.apply_travels();
        output
    }

    /// The console, as the source of a command.
    fn console_source(&self, inform_ops: bool) -> Source {
        Source {
            level: CONSOLE_LEVEL,
            player: None,
            name: Text::literal("Server"),
            informs_admins: inform_ops,
            signed: false,
            chat: None,
            at: None,
            muted: false,
            entity: None,
            looking: [0.0; 2],
            anchored: false,
            forked: false,
            stores: Vec::new(),
            dimension: self.rank(),
        }
    }

    /// Runs a command received by RCON; `inform_ops` is `broadcast-rcon-to-ops`.
    pub fn run_rcon(&mut self, line: &str, inform_ops: bool) -> ConsoleOutput {
        let command = line.strip_prefix('/').unwrap_or(line);
        let source = Source {
            level: CONSOLE_LEVEL,
            player: None,
            name: Text::literal("Rcon"),
            informs_admins: inform_ops,
            signed: false,
            chat: None,
            at: None,
            muted: false,
            entity: None,
            looking: [0.0; 2],
            anchored: false,
            forked: false,
            stores: Vec::new(),
            dimension: self.rank(),
        };
        let mut output = ConsoleOutput {
            reply: Some(String::new()),
            ..ConsoleOutput::default()
        };
        self.run(&source, command, &mut output);
        self.apply_travels();
        output
    }

    /// A command of a sign's text: at the level of a game master, as the player, from the
    /// middle of the sign, telling nobody.
    pub(super) fn sign_command(&mut self, id: i32, middle: [f64; 3], command: &str) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let source = Source {
            level: 2,
            player: Some(id),
            name: decorated_name(playing),
            informs_admins: false,
            signed: false,
            chat: None,
            at: Some(middle),
            muted: true,
            entity: Some(id),
            looking: [0.0; 2],
            anchored: false,
            forked: false,
            stores: Vec::new(),
            dimension: self.rank(),
        };
        let command = command.strip_prefix('/').unwrap_or(command);
        self.run(&source, command, &mut ConsoleOutput::default());
    }

    /// `performUnsignedChatCommand`, then `detectCommandRateSpam`.
    pub(super) fn player_command(
        &mut self,
        id: i32,
        command: &str,
        signed: bool,
        chat: Option<&SignedChat>,
    ) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.acted();
        let uuid = playing.uuid;
        let name = decorated_name(playing);
        let source = Source {
            level: self.commands.level(uuid),
            player: Some(id),
            name,
            informs_admins: true,
            signed,
            chat: chat.cloned(),
            at: None,
            muted: false,
            entity: Some(id),
            looking: [0.0; 2],
            anchored: false,
            forked: false,
            stores: Vec::new(),
            dimension: self.rank(),
        };
        let mut output = ConsoleOutput::default();
        self.run(&source, command, &mut output);
        output.lines.iter().for_each(|line| log::info!("{line}"));
        self.stop_requested |= output.stop;
        let threshold = self.commands.spam_threshold_seconds;
        self.detect_spam(id, threshold, |playing| &mut playing.command_spam);
    }

    /// `detectRateSpam`: a `TickThrottler` which operators may pass.
    pub(super) fn detect_spam(
        &mut self,
        id: i32,
        threshold_seconds: i32,
        counter: impl FnOnce(&mut Playing) -> &mut u32,
    ) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let op = self.commands.operators.contains_key(&playing.uuid);
        let count = counter(playing);
        *count = count.saturating_add(SPAM_STEP);
        let seconds = u32::try_from(threshold_seconds).unwrap_or(0);
        let threshold = seconds.saturating_mul(20);
        if threshold > 0 && *count >= threshold && !op {
            self.expelled.push((id, "disconnect.spam"));
        }
    }

    /// `ServerCommandSuggestionsProvider.tryProcessRequest`, for every player.
    pub(super) fn answer_suggestions(&mut self) {
        if self.players.values().all(|p| p.suggestion.is_none()) {
            return;
        }
        let names: Vec<String> = self.everyone().map(|(_, p)| p.name.clone()).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let asked: Vec<_> = self
            .players
            .iter_mut()
            .filter_map(|(&id, p)| Some((id, p.uuid, p.suggestion.take()?)))
            .collect();
        for (player, uuid, (id, line)) in asked {
            let level = self.commands.level(uuid);
            let start = usize::from(line.starts_with('/'));
            let parsed = TREE.parse(&line, start, level);
            let offered = |offer| match offer {
                Offer::Triggers => self.enabled_triggers(player),
                _ => self.offered(offer),
            };
            let length = line.encode_utf16().count();
            let found = parsed.suggestions_among(length, &names, &offered);
            let values = found.values.iter().take(MAX_SUGGESTIONS);
            let suggestions = values.map(|value| Suggestion {
                text: McString(value.as_str().into()),
                tooltip: None,
            });
            // The line is at most 32500 units long.
            let at = |unit: usize| VarInt(i32::try_from(unit).unwrap_or(0));
            let Some(playing) = self.players.get_mut(&player) else {
                continue;
            };
            playing.send(&Clientbound::CommandSuggestions(CommandSuggestions {
                id: VarInt(id),
                start: at(found.start),
                length: at(found.end - found.start),
                suggestions: List(suggestions.collect()),
            }));
        }
    }

    /// Sends `message` to the source: a system message.
    fn reply(&mut self, source: &Source, message: &Text, output: &mut ConsoleOutput) {
        if source.muted {
            return;
        }
        let Some(id) = source.player else {
            return output.system(message);
        };
        self.tell(id, message);
    }

    /// `ServerPlayer.sendSystemMessage`.
    pub(super) fn tell(&mut self, id: i32, message: &Text) {
        self.tell_all(&[id], message);
    }

    /// What says that a command does not work in the dimension in the fields yet: nobody
    /// comes back in the End.
    fn not_there(&self, command: Option<&Action>) -> Option<Text> {
        let name = match command {
            Some(Action::SpawnPoint) => "spawnpoint",
            Some(Action::WorldSpawn) => "setworldspawn",
            _ => return None,
        };
        let there = super::LEVELS[self.rank()];
        (there == "minecraft:the_end").then(|| {
            Text::literal(format!(
                "/{name} does not work in {there} on this server yet"
            ))
        })
    }

    /// The player `id`, in whichever dimension.
    fn player(&self, id: i32) -> Option<&Playing> {
        let others = self.others.iter();
        let elsewhere = || others.filter_map(|level| level.players.get(&id)).next();
        self.players.get(&id).or_else(elsewhere)
    }

    fn player_mut(&mut self, id: i32) -> Option<&mut Playing> {
        match self.players.get_mut(&id) {
            Some(playing) => Some(playing),
            None => {
                let mut others = self.others.iter_mut();
                others.find_map(|level| level.players.get_mut(&id))
            }
        }
    }

    /// Runs `run` in the dimension of the player `id`: what a command does to them happens
    /// there. In this one for who is no player.
    fn at_player<T>(&mut self, id: i32, run: impl FnOnce(&mut Game) -> T) -> Option<T> {
        let there = self.elsewhere(id).unwrap_or_else(|| self.rank());
        self.in_level(there, run)
    }

    /// The same message to several players, written once.
    fn tell_all(&mut self, ids: &[i32], message: &Text) {
        let Ok(packet) = system_chat(message).or_else(|_| not_delivered(message)) else {
            return;
        };
        for (id, playing) in travel::everyone_mut(&mut self.players, &mut self.others) {
            // `ServerPlayer.acceptsSystemMessages`.
            if ids.contains(&id) && playing.client.chat_visibility != ChatVisibility::Hidden {
                playing.out.push(packet.clone());
            }
        }
    }

    /// `CommandSourceStack.sendFailure`.
    fn fail(&mut self, source: &Source, message: Text, output: &mut ConsoleOutput) {
        if source.forked {
            return;
        }
        let red = Text::literal("").append(message).color(Color::RED);
        self.reply(source, &red, output);
    }

    fn syntax_error(
        &mut self,
        source: &Source,
        error: &SyntaxError,
        command: &str,
        output: &mut ConsoleOutput,
    ) {
        self.fail(source, error.message(), output);
        if let Some(context) = error.context(command) {
            self.fail(source, context, output);
        }
    }

    fn run(&mut self, source: &Source, command: &str, output: &mut ConsoleOutput) {
        let parsed = TREE.parse(command, 0, source.level);
        let stages = match parsed.stages() {
            Ok(stages) => stages,
            Err(error) => return self.syntax_error(source, &error, command, output),
        };
        self.run_chain(source, &stages, command, output);
    }

    /// The command of the last stage of a line, for one source of it.
    fn run_stage(
        &mut self,
        source: &Source,
        stage: &Stage<'_, Action>,
        command: &str,
        output: &mut ConsoleOutput,
    ) {
        // A command runs where its place is.
        if source.dimension != self.rank() {
            self.in_level(source.dimension, |game| {
                game.run_stage(source, stage, command, output);
            });
            return;
        }
        // Each source of a line has its own result, and none until it succeeds.
        output.result = None;
        self.run_action(source, stage, command, output);
        // `locate` answers once its search is done, too late to be stored.
        if !matches!(stage.command, Some(Action::Locate)) {
            self.store_result(&source.stores, output.result);
        }
    }

    fn run_action(
        &mut self,
        source: &Source,
        stage: &Stage<'_, Action>,
        command: &str,
        output: &mut ConsoleOutput,
    ) {
        let argument = || match stage.arguments.last() {
            Some((_, Value::String(text))) => text.as_str(),
            _ => "",
        };
        if let Some(refused) = self.not_there(stage.command) {
            return self.fail(source, refused, output);
        }
        match stage.command {
            Some(Action::Effect(kind)) => {
                self.effect_command(source, *kind, &stage.arguments, output);
            }
            Some(Action::Fill(mode)) => {
                self.fill_command(source, *mode, &stage.arguments, output);
            }
            Some(Action::Clone(how)) => {
                self.clone_command(source, *how, &stage.arguments, output);
            }
            Some(Action::PlaySound(heard)) => {
                self.play_sound_command(source, *heard, &stage.arguments, output);
            }
            Some(Action::StopSound(heard)) => {
                self.stop_sound_command(source, *heard, &stage.arguments, output);
            }
            Some(Action::Particle { force }) => {
                self.particle_command(source, *force, &stage.arguments, output);
            }
            Some(Action::Tellraw) => self.tellraw_command(source, &stage.arguments, output),
            Some(Action::Title(part)) => {
                self.title_command(source, *part, &stage.arguments, output);
            }
            Some(Action::Enchant) => self.enchant_command(source, &stage.arguments, output),
            Some(Action::Damage) => self.damage_command(source, &stage.arguments, output),
            Some(Action::Tag(asked)) => {
                self.tag_command(source, *asked, &stage.arguments, output);
            }
            Some(Action::Attribute(asked)) => {
                self.attribute_command(source, *asked, &stage.arguments, output);
            }
            Some(Action::Clear) => self.clear_command(source, &stage.arguments, output),
            Some(Action::Advancement { grant, mode }) => {
                self.advancement_command(source, *grant, *mode, &stage.arguments, output);
            }
            Some(Action::Recipe { give }) => {
                self.recipe_command(source, *give, &stage.arguments, output);
            }
            Some(Action::Experience(asked)) => {
                self.experience_command(source, *asked, &stage.arguments, output);
            }
            Some(Action::GameMode) => {
                if let Some((_, Value::GameMode(mode))) = stage.arguments.first() {
                    let target = match stage.arguments.get(1) {
                        Some((_, Value::Selector(target))) => Some(&**target),
                        _ => None,
                    };
                    self.game_mode_command(source, *mode, target, output);
                }
            }
            Some(Action::Give) => {
                if let [
                    (_, Value::Selector(targets)),
                    (_, Value::Item(item)),
                    rest @ ..,
                ] = &stage.arguments[..]
                {
                    let count = match rest {
                        [(_, Value::Integer(count))] => *count,
                        _ => 1,
                    };
                    self.give_command(source, targets, item, count, output);
                }
            }
            Some(Action::Help) => {
                let usages = TREE.smart_usage(Tree::<Action>::ROOT, source.level);
                output.result = Some(admin::count(usages.len()));
                for usage in usages {
                    self.reply(source, &Text::literal(format!("/{usage}")), output);
                }
            }
            Some(Action::HelpOn) => self.help_on(source, argument(), output),
            Some(Action::Kill) => {
                let targets = match stage.arguments.first() {
                    Some((_, Value::Selector(targets))) => Some(&**targets),
                    _ => None,
                };
                self.kill_command(source, targets, output);
            }
            Some(Action::SpawnPoint) => {
                self.spawn_point_command(source, &stage.arguments, output);
            }
            Some(Action::WorldSpawn) => {
                self.world_spawn_command(source, &stage.arguments, output);
            }
            Some(Action::Summon) => self.summon_command(source, &stage.arguments, output),
            Some(Action::List) => self.list(source, false, output),
            Some(Action::ListUuids) => self.list(source, true, output),
            // A player's message argument must be signed.
            Some(command_kind)
                if is_signable(command_kind, stage.arguments.len())
                    && source.player.is_some()
                    && source.chat.is_none()
                    && self.enforces_secure_profile() =>
            {
                let name = source.name.plain();
                let key = match source.signed {
                    true => "chat.disabled.missingProfileKey",
                    false => "chat.disabled.invalid_command_signature",
                };
                if source.signed {
                    let reason = Text::translatable(key).plain();
                    log::warn!("Failed to update secure chat state for {name}: '{reason}'");
                } else {
                    log::error!(
                        "Received unsigned command packet from {name}, but the command requires \
                         signable arguments: {command}"
                    );
                }
                let message = Text::translatable(key).color(Color::RED);
                self.reply(source, &message, output);
            }
            Some(Action::Random(what)) => {
                self.random_command(source, *what, &stage.arguments, output);
            }
            Some(Action::Rotate) => {
                self.rotate_command(source, &stage.arguments, output);
            }
            Some(Action::Teleport) => {
                self.teleport_command(source, &stage.arguments, output);
            }
            Some(Action::SetBlock(mode)) => {
                self.set_block_command(source, *mode, &stage.arguments, output);
            }
            Some(Action::Locate) => self.locate_command(source, &stage.arguments, output),
            Some(Action::Tick(asked)) => {
                self.tick_command(source, *asked, &stage.arguments, output);
            }
            Some(Action::Forceload(asked)) => {
                self.forceload_command(source, *asked, &stage.arguments, output);
            }
            Some(Action::Say) => {
                let shape = "chat.type.announcement";
                self.announce(source, SAY, shape, argument(), output);
            }
            Some(Action::Me) => {
                self.announce(source, EMOTE, "chat.type.emote", argument(), output);
            }
            Some(Action::Msg) => {
                if let Some((_, Value::Selector(targets))) = stage.arguments.first() {
                    self.msg(source, targets, argument(), output);
                }
            }
            Some(Action::Stop) => {
                let message = Text::translatable("commands.stop.stopping");
                self.succeed(source, message, true, 1, output);
                output.stop = true;
            }
            Some(Action::Kick) => {
                if let Some((_, Value::Selector(targets))) = stage.arguments.first() {
                    let reason = (stage.arguments.len() > 1).then(argument);
                    reason.inspect(|reason| warn_of_selectors(reason));
                    self.kick_command(source, targets, reason, output);
                }
            }
            Some(Action::Ban) => {
                if let Some((_, target)) = stage.arguments.first() {
                    let reason = (stage.arguments.len() > 1).then(argument);
                    reason.inspect(|reason| warn_of_selectors(reason));
                    self.ban_command(source, target, reason, output);
                }
            }
            Some(Action::BanIp) => {
                // A selector is no address.
                if let Some((_, value)) = stage.arguments.first() {
                    let target = match value {
                        Value::String(target) => target.as_str(),
                        _ => "",
                    };
                    let reason = (stage.arguments.len() > 1).then(argument);
                    reason.inspect(|reason| warn_of_selectors(reason));
                    self.ban_ip_command(source, target, reason, output);
                }
            }
            Some(Action::BanList(shown)) => self.banlist_command(source, *shown, output),
            Some(Action::PardonIp) => self.pardon_ip_command(source, argument(), output),
            Some(Action::DefaultGameMode) => {
                if let Some((_, Value::GameMode(mode))) = stage.arguments.first() {
                    self.default_game_mode_command(source, *mode, output);
                }
            }
            Some(Action::Difficulty(wanted)) => {
                self.difficulty_command(source, *wanted, output);
            }
            Some(Action::Seed) => self.seed_command(source, output),
            Some(Action::SaveAll(flush)) => self.save_all_command(source.clone(), *flush, output),
            Some(Action::AutoSave(saves)) => self.auto_save_command(source, *saves, output),
            Some(Action::IdleTimeout) => {
                if let Some((_, Value::Integer(minutes))) = stage.arguments.first() {
                    self.idle_timeout_command(source, *minutes, output);
                }
            }
            Some(Action::Time(what)) => {
                self.time_command(source, *what, &stage.arguments, output);
            }
            Some(Action::GameRule(name)) => {
                self.game_rule_command(source, name, &stage.arguments, output);
            }
            Some(Action::Weather(what)) => {
                self.weather_command(source, *what, &stage.arguments, output);
            }
            Some(Action::WorldBorder(change)) => {
                self.world_border_command(source, *change, &stage.arguments, output);
            }
            Some(Action::Change(list)) => {
                if let Some((_, target)) = stage.arguments.first() {
                    self.change_list(source, target, *list, output);
                }
            }
            Some(Action::Whitelist(action)) => self.whitelist_command(source, *action, output),
            Some(Action::DataGet) => self.data_get_command(source, &stage.arguments, output),
            Some(Action::DataChange(change)) => {
                self.data_change_command(source, *change, &stage.arguments, output);
            }
            Some(Action::Scoreboard(asked)) => {
                self.scoreboard_command(source, *asked, &stage.arguments, output);
            }
            Some(Action::Trigger(asked)) => {
                self.trigger_command(source, *asked, &stage.arguments, output);
            }
            Some(Action::Execute(step)) => {
                self.condition_command(source, *step, &stage.arguments, output);
            }
            None => {}
        }
    }

    /// `help <command>`.
    fn help_on(&mut self, source: &Source, command: &str, output: &mut ConsoleOutput) {
        let parsed = TREE.parse(command, 0, source.level);
        let Some(node) = parsed.last_node() else {
            let message = Text::translatable("commands.help.failed");
            return self.fail(source, message, output);
        };
        let usages = TREE.smart_usage(node, source.level);
        output.result = Some(admin::count(usages.len()));
        for usage in usages {
            let line = Text::literal(format!("/{command} {usage}"));
            self.reply(source, &line, output);
        }
    }

    /// `ListPlayersCommand`.
    fn list(&mut self, source: &Source, uuids: bool, output: &mut ConsoleOutput) {
        let message = self.list_message(uuids);
        output.result = Some(admin::count(self.len()));
        self.reply(source, &message, output);
    }

    fn list_message(&self, uuids: bool) -> Text {
        let name = |playing: &Playing| {
            if !uuids {
                return decorated_name(playing);
            }
            let uuid = hyphenated(playing.uuid);
            let name = Text::literal(playing.name.clone());
            Text::translatable("commands.list.nameAndId")
                .arg(name)
                .arg(uuid)
        };
        let list = format_list(self.everyone().map(|(_, playing)| name(playing)).collect());
        let online = i32::try_from(self.len()).unwrap_or(i32::MAX);
        Text::translatable("commands.list.players")
            .arg(online)
            .arg(self.rules.max_players)
            .arg(Arg::from(list))
    }

    /// `SayCommand` and `EmoteCommands`: a message to everyone, shown as `shape` in the
    /// log.
    fn announce(
        &mut self,
        source: &Source,
        kind: &str,
        shape: &str,
        message: &str,
        output: &mut ConsoleOutput,
    ) {
        output.result = Some(1);
        warn_of_selectors(message);
        let shown = Text::translatable(shape.to_owned())
            .arg(source.name.clone())
            .arg(Text::literal(message.to_owned()));
        let secure = not_secure(source.chat.as_ref());
        output.lines.push(format!("{secure}{}", shown.plain()));
        let bound = Bound {
            kind,
            name: &source.name,
            target: None,
        };
        self.send_message(source, &bound, message, None);
    }

    /// `MsgCommand`: each target hears the message, after its sender is shown to whom it
    /// goes.
    fn msg(
        &mut self,
        source: &Source,
        targets: &Selector,
        message: &str,
        output: &mut ConsoleOutput,
    ) {
        let targets = self.find_players(source, targets);
        if targets.is_empty() {
            let missing = Text::translatable("argument.entity.notfound.player");
            return self.fail(source, missing, output);
        }
        warn_of_selectors(message);
        output.result = Some(admin::count(targets.len()));
        for id in targets {
            let Some(target) = self.player(id).map(decorated_name) else {
                continue;
            };
            let outgoing = Bound {
                kind: MSG_OUTGOING,
                name: &source.name,
                target: Some(&target),
            };
            // `CommandSourceStack.sendChatMessage`: whom it runs as, if a player.
            if let Some(sender) = source.entity.filter(|&id| self.player(id).is_some()) {
                self.send_message(source, &outgoing, message, Some(sender));
            } else {
                // `msg_command_outgoing`, decorated by who is no player.
                let mut shown = Text::translatable("commands.message.display.outgoing")
                    .arg(target.clone())
                    .arg(Text::literal(message.to_owned()))
                    .color(Color::GRAY);
                shown.style_mut().italic = Some(true);
                self.reply(source, &shown, output);
            }
            let incoming = Bound {
                kind: MSG_INCOMING,
                name: &source.name,
                target: None,
            };
            self.send_message(source, &incoming, message, Some(id));
        }
    }

    /// `resolveChatMessage` then `sendChatMessage`, to `to` or to everyone. A player who
    /// signs the command sends a message of their own, even unsigned
    /// (`SignedMessageChain.Decoder.unsigned`); any other is one of the server, disguised.
    fn send_message(&mut self, source: &Source, bound: &Bound, message: &str, to: Option<i32>) {
        if let Some(sender) = source.player.filter(|_| source.signed) {
            if let Some(sender) = self.player(sender).map(|p| p.uuid) {
                let chat = source.chat.as_ref();
                self.send_player_chat(bound, sender, message, chat, to);
            }
        } else if let Some(packet) = disguised(bound, message) {
            for playing in readers(&mut self.players, &mut self.others, to) {
                playing.out.push(packet.clone());
            }
        }
    }

    /// `CommandSourceStack.broadcastToAdmins`.
    fn inform_ops(&mut self, source: &Source, message: Text, output: &mut ConsoleOutput) {
        let mut shown = Text::translatable("chat.type.admin")
            .arg(source.name.clone())
            .arg(message)
            .color(Color::GRAY);
        shown.style_mut().italic = Some(true);
        if let Ok(packet) = system_chat(&shown) {
            let operators = &self.commands.operators;
            for (id, playing) in travel::everyone_mut(&mut self.players, &mut self.others) {
                // `ServerPlayer.acceptsSystemMessages`.
                if Some(id) != source.player
                    && operators.contains_key(&playing.uuid)
                    && playing.client.chat_visibility != ChatVisibility::Hidden
                {
                    playing.out.push(packet.clone());
                }
            }
        }
        // `log-admin-commands`, for what the server did not run itself.
        if source.player.is_some() || output.reply.is_some() {
            output.lines.push(format!("System chat: {}", shown.plain()));
        }
    }
}

/// Whether what `command` executes with `arguments` arguments has a message, which a
/// player signs.
fn is_signable(command: &Action, arguments: usize) -> bool {
    match command {
        Action::Me | Action::Msg | Action::Say => true,
        Action::Kick | Action::Ban | Action::BanIp => arguments > 1,
        _ => false,
    }
}

/// `ComponentUtils.formatList`: a single element stands for itself.
fn format_list(mut names: Vec<Text>) -> Text {
    if names.len() == 1 {
        return names.remove(0);
    }
    let separator = || Text::literal(", ").color(Color::GRAY);
    let joined = names.into_iter().enumerate();
    joined.fold(Text::literal(""), |list, (i, name)| match i {
        0 => list.append(name),
        _ => list.append(separator()).append(name),
    })
}

/// Whether vanilla would read a selector in `message`: `@` followed by a known type. It
/// leaves the other `@` as written.
fn holds_selector(message: &str) -> bool {
    let types = |pair: &[u8]| pair[0] == b'@' && b"aenprs".contains(&pair[1]);
    message.as_bytes().windows(2).any(types)
}

/// Vanilla would replace the selectors of `message`: it is sent as written, and says so.
fn warn_of_selectors(message: &str) {
    if holds_selector(message) {
        log::warn!("Selectors are not supported yet in messages: {message}");
    }
}

/// What `ServerPlayer.sendSystemMessage` sends when a message cannot be written, as one
/// whose strings are over the limit of NBT: its first 256 units.
fn not_delivered(message: &Text) -> Result<Out, Error> {
    let units: Vec<u16> = message.plain().encode_utf16().take(256).collect();
    let contents = Text::literal(String::from_utf16_lossy(&units)).color(Color::YELLOW);
    let shown = Text::translatable("multiplayer.message_not_delivered").arg(contents);
    system_chat(&shown.color(Color::RED))
}

pub(super) fn network_nbt(text: &Text) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    blazerod_nbt::write_network(Some(&text.to_nbt()), &mut bytes).ok()?;
    Some(bytes)
}

fn disguised(bound: &Bound, message: &str) -> Option<Out> {
    let kind = CHAT_TYPE.registry.id(bound.kind)?;
    let content = network_nbt(&Text::literal(message.to_owned()))?;
    let name = network_nbt(bound.name)?;
    let target = bound.target.and_then(network_nbt);
    encoded(&Clientbound::DisguisedChat(DisguisedChat {
        content: blazerod_protocol::RawNbt(&content),
        chat_type: VarInt(i32::from(kind) + 1),
        name: blazerod_protocol::RawNbt(&name),
        target_name: target.as_deref().map(blazerod_protocol::RawNbt),
    }))
    .ok()
}

#[cfg(test)]
mod result_tests;
#[cfg(test)]
mod tests;
