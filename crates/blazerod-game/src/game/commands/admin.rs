//! `OpCommand`, `DeOpCommands`, `WhitelistCommand`, `KickCommand`, the ban and pardon
//! commands and `BanListCommands`, over the lists of [`Access`].
//!
//! [`Access`]: crate::game::access::Access

use std::net::IpAddr;

use blazerod_text::Text;

use super::{ConsoleOutput, Source, format_list};
use crate::command::{Offer, Selector, Value};
use crate::game::scoreboard::Criterion;
use crate::game::{Game, Playing, decorated_name};

const BANNED: &str = "multiplayer.disconnect.banned";
const IP_BANNED: &str = "multiplayer.disconnect.ip_banned";
const NOT_WHITELISTED: &str = "multiplayer.disconnect.not_whitelisted";

/// A size as the number a command gives back.
pub(super) fn count(size: usize) -> i32 {
    i32::try_from(size).unwrap_or(i32::MAX)
}

/// `BanListEntry.getReasonMessage`.
fn reason_message(reason: Option<&str>) -> Text {
    match reason {
        Some(reason) => Text::literal(reason.to_owned()),
        None => Text::translatable("multiplayer.disconnect.banned.reason.default"),
    }
}

/// What `banlist` shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Bans {
    All,
    Players,
    Ips,
}

/// What `whitelist` is asked without players.
#[derive(Debug, Clone, Copy)]
pub(super) enum Whitelist {
    On,
    Off,
    List,
    Reload,
}

impl Game {
    /// `GameProfileArgument.Result.getNames`: the players a selector or a name designates.
    fn profiles(&mut self, source: &Source, value: &Value) -> Result<Vec<(u128, String)>, Text> {
        match value {
            Value::Selector(selector) => {
                let found = self.find_players(source, selector);
                let players = found.iter().filter_map(|&id| self.player(id));
                let profiles: Vec<_> = players.map(|p| (p.uuid, p.name.clone())).collect();
                match profiles.is_empty() {
                    true => Err(Text::translatable("argument.entity.notfound.player")),
                    false => Ok(profiles),
                }
            }
            Value::String(name) => {
                let found = self.access.as_mut().and_then(|a| a.profile(name));
                let unknown = || Text::translatable("argument.player.unknown");
                Ok(vec![found.ok_or_else(unknown)?])
            }
            _ => Ok(Vec::new()),
        }
    }

    /// `sendSuccess`: to the source, and with `broadcast` to the other operators; `result`
    /// is the number vanilla's command gives back.
    pub(super) fn succeed(
        &mut self,
        source: &Source,
        message: Text,
        broadcast: bool,
        result: i32,
        output: &mut ConsoleOutput,
    ) {
        output.result = Some(result);
        self.reply(source, &message, output);
        if broadcast && source.informs_admins {
            self.inform_ops(source, message, output);
        }
    }

    /// `op`, `deop`, `whitelist add` and `remove`, and `pardon`: each player the change
    /// applies to is named, and none at all is a failure.
    pub(super) fn change_list(
        &mut self,
        source: &Source,
        target: &Value,
        list: Offer,
        output: &mut ConsoleOutput,
    ) {
        let profiles = match self.profiles(source, target) {
            Ok(profiles) => profiles,
            Err(message) => return self.fail(source, message, output),
        };
        let key = match list {
            Offer::NonOps => "commands.op",
            Offer::Ops => "commands.deop",
            Offer::Unlisted => "commands.whitelist.add",
            Offer::Banned => "commands.pardon",
            _ => "commands.whitelist.remove",
        };
        let mut changed = 0;
        for (uuid, name) in profiles {
            let operator = self.commands.operators.contains_key(&uuid);
            let Some(access) = &mut self.access else {
                return;
            };
            match list {
                Offer::NonOps if !operator => {
                    let level = access.op(uuid, &name);
                    self.commands.operators.insert(uuid, level);
                    self.resend_permissions(uuid);
                }
                Offer::Ops if operator => {
                    access.deop(uuid);
                    self.commands.operators.remove(&uuid);
                    self.resend_permissions(uuid);
                }
                Offer::Unlisted if !access.listed(uuid) => access.list(uuid, &name),
                Offer::Listed if access.listed(uuid) => access.unlist(uuid),
                Offer::Banned if access.pardon(uuid) => {}
                _ => continue,
            }
            changed += 1;
            let message = Text::translatable(format!("{key}.success")).arg(Text::literal(name));
            self.succeed(source, message, true, changed, output);
        }
        if changed == 0 {
            let message = Text::translatable(format!("{key}.failed"));
            return self.fail(source, message, output);
        }
        if matches!(list, Offer::Ops | Offer::Listed) {
            self.kick_unlisted();
        }
    }

    pub(super) fn whitelist_command(
        &mut self,
        source: &Source,
        action: Whitelist,
        output: &mut ConsoleOutput,
    ) {
        let Some(access) = &mut self.access else {
            return;
        };
        let (message, broadcast) = match action {
            Whitelist::On | Whitelist::Off => {
                let on = matches!(action, Whitelist::On);
                if access.using_whitelist() == on {
                    let key = if on { "alreadyOn" } else { "alreadyOff" };
                    let message = Text::translatable(format!("commands.whitelist.{key}"));
                    return self.fail(source, message, output);
                }
                access.set_using_whitelist(on);
                let key = if on { "enabled" } else { "disabled" };
                (format!("commands.whitelist.{key}"), true)
            }
            Whitelist::Reload => {
                access.reload_whitelist();
                ("commands.whitelist.reloaded".to_owned(), true)
            }
            Whitelist::List => {
                let names = access.listed_names();
                let listed = count(names.len());
                let message = match names.len() {
                    0 => Text::translatable("commands.whitelist.none"),
                    count => Text::translatable("commands.whitelist.list")
                        .arg(i32::try_from(count).unwrap_or(i32::MAX))
                        .arg(Text::literal(names.join(", "))),
                };
                return self.succeed(source, message, false, listed, output);
            }
        };
        self.succeed(source, Text::translatable(message), broadcast, 1, output);
        if matches!(action, Whitelist::On | Whitelist::Reload) {
            self.kick_unlisted();
        }
    }

    /// `kick <targets> [<reason>]`.
    pub(super) fn kick_command(
        &mut self,
        source: &Source,
        targets: &Selector,
        reason: Option<&str>,
        output: &mut ConsoleOutput,
    ) {
        let targets = self.find_players(source, targets);
        if targets.is_empty() {
            let missing = Text::translatable("argument.entity.notfound.player");
            return self.fail(source, missing, output);
        }
        let reason = match reason {
            Some(reason) => Text::literal(reason.to_owned()),
            None => Text::translatable("multiplayer.disconnect.kicked"),
        };
        let kicked = count(targets.len());
        for id in targets {
            let Some(name) = self.player(id).map(decorated_name) else {
                continue;
            };
            self.dismissed.push((id, reason.clone()));
            let message = Text::translatable("commands.kick.success")
                .arg(name)
                .arg(reason.clone());
            self.succeed(source, message, true, kicked, output);
        }
    }

    /// `ban <targets> [<reason>]`.
    pub(super) fn ban_command(
        &mut self,
        source: &Source,
        target: &Value,
        reason: Option<&str>,
        output: &mut ConsoleOutput,
    ) {
        let profiles = match self.profiles(source, target) {
            Ok(profiles) => profiles,
            Err(message) => return self.fail(source, message, output),
        };
        let mut banned = 0;
        for (uuid, name) in profiles {
            let Some(access) = &mut self.access else {
                return;
            };
            if access.banned(uuid) {
                continue;
            }
            // `getTextName`.
            access.ban(uuid, &name, &source.name.plain(), reason);
            banned += 1;
            let message = Text::translatable("commands.ban.success")
                .arg(Text::literal(name))
                .arg(reason_message(reason));
            self.succeed(source, message, true, banned, output);
            let online = self.entity_id(uuid);
            if let Some(id) = online {
                self.dismissed.push((id, Text::translatable(BANNED)));
            }
        }
        if banned == 0 {
            let message = Text::translatable("commands.ban.failed");
            self.fail(source, message, output);
        }
    }

    /// `ban-ip <target> [<reason>]`: an address, or a player online.
    pub(super) fn ban_ip_command(
        &mut self,
        source: &Source,
        target: &str,
        reason: Option<&str>,
        output: &mut ConsoleOutput,
    ) {
        let listed = self.everyone().map(|(id, p)| (id, p.uuid));
        let online: Vec<(i32, u128)> = listed.collect();
        let Some(access) = &mut self.access else {
            return;
        };
        let ip = match target.parse::<IpAddr>() {
            // As the list is compared: an IPv4 written as IPv6 is that IPv4.
            Ok(ip) => Some(ip.to_canonical().to_string()),
            Err(_) => {
                let named = |p: &&Playing| p.name.eq_ignore_ascii_case(target);
                let others = self.others.iter().flat_map(|level| level.players.values());
                let player = self.players.values().chain(others).find(named);
                player.and_then(|p| access.address(p.uuid))
            }
        };
        let Some(ip) = ip else {
            let message = Text::translatable("commands.banip.invalid");
            return self.fail(source, message, output);
        };
        if access.ip_banned(&ip) {
            let message = Text::translatable("commands.banip.failed");
            return self.fail(source, message, output);
        }
        let there = online
            .into_iter()
            .filter(|&(_, uuid)| access.address(uuid).as_ref() == Some(&ip));
        let there: Vec<i32> = there.map(|(id, _)| id).collect();
        access.ban_ip(&ip, &source.name.plain(), reason);
        // `BanIpCommands`: how many it shuts out who were there.
        let shut = count(there.len());
        let message = Text::translatable("commands.banip.success")
            .arg(Text::literal(ip))
            .arg(reason_message(reason));
        self.succeed(source, message, true, shut, output);
        if there.is_empty() {
            return;
        }
        let names = there.iter().filter_map(|&id| self.player(id));
        let names = format_list(names.map(decorated_name).collect());
        let message = Text::translatable("commands.banip.info")
            .arg(i32::try_from(there.len()).unwrap_or(i32::MAX))
            .arg(names);
        self.succeed(source, message, true, shut, output);
        for id in there {
            self.dismissed.push((id, Text::translatable(IP_BANNED)));
        }
    }

    /// `pardon-ip <target>`.
    pub(super) fn pardon_ip_command(
        &mut self,
        source: &Source,
        ip: &str,
        output: &mut ConsoleOutput,
    ) {
        let Some(access) = &mut self.access else {
            return;
        };
        if access.pardon_ip(ip) {
            let message = Text::translatable("commands.pardonip.success");
            let message = message.arg(Text::literal(ip.to_owned()));
            return self.succeed(source, message, true, 1, output);
        }
        let key = match ip.parse::<IpAddr>() {
            Ok(_) => "commands.pardonip.failed",
            Err(_) => "commands.pardonip.invalid",
        };
        self.fail(source, Text::translatable(key), output);
    }

    /// `banlist [ips|players]`.
    pub(super) fn banlist_command(
        &mut self,
        source: &Source,
        shown: Bans,
        output: &mut ConsoleOutput,
    ) {
        let Some(access) = &self.access else {
            return;
        };
        let mut entries = Vec::new();
        if shown != Bans::Ips {
            entries.extend(access.bans());
        }
        if shown != Bans::Players {
            entries.extend(access.ip_bans());
        }
        let listed = entries.len();
        let message = match listed {
            0 => Text::translatable("commands.banlist.none"),
            count => Text::translatable("commands.banlist.list")
                .arg(i32::try_from(count).unwrap_or(i32::MAX)),
        };
        let entries_shown = count(listed);
        self.succeed(source, message, false, entries_shown, output);
        for entry in entries {
            let message = Text::translatable("commands.banlist.entry")
                .arg(Text::literal(entry.name))
                .arg(Text::literal(entry.source))
                .arg(reason_message(entry.reason.as_deref()));
            self.succeed(source, message, false, entries_shown, output);
        }
    }

    /// `MinecraftServer.kickUnlistedPlayers`.
    fn kick_unlisted(&mut self) {
        let Some(access) = &self.access else {
            return;
        };
        if !access.enforces_whitelist() || !access.using_whitelist() {
            return;
        }
        let all: Vec<(i32, u128)> = self.everyone().map(|(id, p)| (id, p.uuid)).collect();
        let Some(access) = &self.access else {
            return;
        };
        for (id, uuid) in all {
            // The file only: an operator who is not in it leaves too.
            if !access.listed(uuid) {
                self.expelled.push((id, NOT_WHITELISTED));
            }
        }
    }

    /// The names a list argument offers.
    pub(super) fn offered(&self, offer: Offer) -> Vec<String> {
        if offer == Offer::AllTriggers {
            let all = self.scoreboard.objectives().iter();
            let triggers = all.filter(|one| one.criterion == Criterion::Trigger);
            return triggers.map(|one| one.name.clone()).collect();
        }
        if offer == Offer::Storage {
            return self.command_storage.ids();
        }
        if let Offer::Literals(words) = offer {
            return words.iter().map(|&word| word.to_owned()).collect();
        }
        if offer == Offer::Sequences {
            return self.loot.sequences.names().map(str::to_owned).collect();
        }
        let Some(access) = &self.access else {
            return Vec::new();
        };
        let online = |keep: &dyn Fn(u128) -> bool| {
            let kept = self.everyone().map(|(_, p)| p).filter(|p| keep(p.uuid));
            kept.map(|p| p.name.clone()).collect()
        };
        match offer {
            Offer::Online
            | Offer::Storage
            | Offer::Sequences
            | Offer::Literals(_)
            | Offer::Triggers
            | Offer::AllTriggers => Vec::new(),
            Offer::Banned => access.bans().into_iter().map(|b| b.name).collect(),
            Offer::BannedIps => access.ip_bans().into_iter().map(|b| b.name).collect(),
            Offer::Ops => access.op_names(),
            Offer::NonOps => online(&|uuid| !self.commands.operators.contains_key(&uuid)),
            Offer::Listed => access.listed_names(),
            Offer::Unlisted => online(&|uuid| !access.listed(uuid)),
        }
    }
}
