//! Who may enter: `banned-players.json`, `banned-ips.json`, `whitelist.json` and `ops.json`
//! (`StoredUserList`), and the checks of `DedicatedPlayerList.canPlayerLogin`. They are read
//! at startup, and written back when a command changes them, on a thread of their own
//! ([`files`]).
//!
//! What cannot be applied stops the start. Vanilla warns about a file it cannot read, then
//! writes an empty one over it, and drops the entries it cannot use.

use std::collections::HashMap;
use std::fmt;
use std::fs::OpenOptions;
use std::hash::Hash;
use std::io::{ErrorKind, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use blazerod_game::game::access::{Access, Banned};
use blazerod_text::Text;
use blazerod_world::save::hyphenated;
use serde_json::{Map, Value};

use crate::config::Config;
use crate::network::{Sessions, offline_uuid};
use crate::properties::date::java_ban_date;
use bans::Ban;
use files::{Writer, render};
use usercache::UserCache;

mod bans;
mod files;
mod usercache;

/// `BanListEntry.DATE_FORMAT`.
pub(crate) const DATE_FORMAT: &str = "%Y-%m-%d %H:%M:%S %z";
/// The lists of servers older than UUIDs, which vanilla converts.
const OLD_FILES: [&str; 4] = [
    "banned-players.txt",
    "banned-ips.txt",
    "ops.txt",
    "white-list.txt",
];

type Entry = Map<String, Value>;

/// A line of `whitelist.json`, and the user of a line of `ops.json`.
struct Listed {
    uuid: u128,
    name: String,
    /// What the server does not read, written back as it was: vanilla drops it.
    extra: Entry,
}

struct Op {
    user: Listed,
    level: u8,
    bypasses_limit: bool,
}

pub struct Lists {
    dir: PathBuf,
    bans: Vec<(Listed, Ban)>,
    ip_bans: Vec<(String, Ban)>,
    /// The address of each player who entered, for `ban-ip`.
    addresses: HashMap<u128, IpAddr>,
    /// `white-list`.
    whitelisting: bool,
    enforce_whitelist: bool,
    /// In the order of the file, then of the additions.
    whitelist: Vec<Listed>,
    /// The file could not be read again: it is not written over.
    whitelist_unread: bool,
    ops: Vec<Op>,
    max_players: i32,
    op_permission_level: u8,
    online_mode: bool,
    cache: UserCache,
    /// Mojang's services, once the network has started.
    services: Arc<OnceLock<Arc<Sessions>>>,
    writer: Writer,
}

impl Lists {
    /// The lists of the server directory `dir`; the absent ones are created empty.
    pub fn load(dir: &Path, config: &Config) -> Result<Self, String> {
        if let Some(old) = OLD_FILES.iter().find(|name| dir.join(name).is_file()) {
            return Err(format!(
                "{old} is a list from an old server, which BlazerodMC does not convert: \
                 start the vanilla server once, or move the file away"
            ));
        }
        let ops = read(dir, "ops.json", |e| {
            // `getAsBoolean`, which reads a string too.
            let bypasses = text(e, "bypassesPlayerLimit")?;
            let bypasses_limit = bypasses.is_some_and(|b| b.eq_ignore_ascii_case("true"));
            // `PermissionLevel.byId` clamps; absent is level 0.
            let level = text(e, "level")?.and_then(|level| level.parse::<i64>().ok());
            let level = level.unwrap_or(0).clamp(0, 4) as u8;
            let user = listed(e, &["level", "bypassesPlayerLimit"])?;
            let op = Op {
                user,
                level,
                bypasses_limit,
            };
            Ok((op.user.uuid, op))
        })?;
        let whitelist = read_whitelist(dir)?;
        let bans = read(dir, "banned-players.json", |e| {
            let user = listed(e, &["created", "source", "expires", "reason"])?;
            Ok((user.uuid, (user, Ban::read(e, &["uuid", "name"])?)))
        })?;
        let ip_bans = read(dir, "banned-ips.json", |e| {
            let ip = text(e, "ip")?.ok_or("no \"ip\"")?;
            if !is_address(&ip) {
                log::warn!("No address is written \"{ip}\": this ban applies to nobody");
            }
            Ok((ip.clone(), (ip, Ban::read(e, &["ip"])?)))
        })?;
        let writer = Writer::start().map_err(|error| format!("cannot start a thread: {error}"))?;
        Ok(Self {
            dir: dir.to_owned(),
            bans: keyed(bans),
            ip_bans: keyed(ip_bans),
            addresses: HashMap::new(),
            whitelisting: config.white_list,
            enforce_whitelist: config.enforce_whitelist,
            whitelist,
            whitelist_unread: false,
            ops: keyed(ops),
            max_players: config.max_players,
            op_permission_level: config.op_permission_level,
            online_mode: config.online_mode,
            cache: UserCache::load(dir),
            services: Arc::default(),
            writer,
        })
    }

    /// `usercache.json` is in the universe folder (`Services.create`).
    pub fn cache_in(&mut self, universe: &Path) {
        self.cache = UserCache::load(universe);
    }

    /// Where the network leaves the access to Mojang's services.
    pub fn services(&self) -> Arc<OnceLock<Arc<Sessions>>> {
        self.services.clone()
    }

    fn ban_of(&self, uuid: u128) -> Option<&Ban> {
        let found = self.bans.iter().find(|(user, _)| user.uuid == uuid);
        found.map(|(_, ban)| ban).filter(|ban| ban.active())
    }

    fn ip_ban_of(&self, ip: &str) -> Option<&Ban> {
        let found = self.ip_bans.iter().find(|(banned, _)| banned == ip);
        found.map(|(_, ban)| ban).filter(|ban| ban.active())
    }

    fn save_bans(&self) {
        let ordered = java_order(&self.bans, |(user, _)| hyphenated(user.uuid));
        let entries = ordered.into_iter().map(|(user, ban)| {
            let mut fields = ban.fields(user.fields());
            fields.extend(user.extra.clone());
            fields
        });
        let path = self.dir.join("banned-players.json");
        self.writer.file(path, render(entries));
    }

    fn save_ip_bans(&self) {
        let ordered = java_order(&self.ip_bans, |(ip, _)| ip.clone());
        let entries = ordered
            .into_iter()
            .map(|(ip, ban)| ban.fields(vec![("ip".to_owned(), ip.clone().into())]));
        let path = self.dir.join("banned-ips.json");
        self.writer.file(path, render(entries));
    }

    fn operator(&self, uuid: u128) -> Option<&Op> {
        self.ops.iter().find(|op| op.user.uuid == uuid)
    }

    fn save_ops(&self) {
        let entries = java_order(&self.ops, |op| hyphenated(op.user.uuid))
            .into_iter()
            .map(|op| {
                let mut fields = op.user.fields();
                fields.push(("level".to_owned(), op.level.into()));
                fields.push(("bypassesPlayerLimit".to_owned(), op.bypasses_limit.into()));
                fields.extend(op.user.extra.clone());
                fields
            });
        self.writer.file(self.dir.join("ops.json"), render(entries));
    }

    /// The profile of a name without services: of who was seen or is listed with this very
    /// name, else with it in another case, else of this name as typed. Vanilla asks Mojang
    /// even offline, and hashes the name in lower case: neither UUID is that of the player
    /// who then joins offline.
    fn offline_profile(&self, name: &str, seen: Option<(u128, String)>) -> (u128, String) {
        if let Some(exact) = seen.clone().filter(|(_, seen)| seen == name) {
            return exact;
        }
        let users = || {
            let ops = self.ops.iter().map(|op| &op.user);
            let banned = self.bans.iter().map(|(user, _)| user);
            ops.chain(&self.whitelist).chain(banned)
        };
        let lower = name.to_lowercase();
        let profile = |user: &Listed| (user.uuid, user.name.clone());
        let exact = users().find(|user| user.name == name).map(profile);
        let other = || users().find(|user| user.name.to_lowercase() == lower);
        exact
            .or(seen)
            .or_else(|| other().map(profile))
            .unwrap_or_else(|| (offline_uuid(name).0, name.to_owned()))
    }

    fn save_whitelist(&self) {
        if self.whitelist_unread {
            let path = self.dir.join("whitelist.json");
            log::warn!(
                "The change to the white-list is not saved: {} could not be read, and is left \
                 as it is. Correct it, run `whitelist reload`, then make the change again",
                path.display()
            );
            return;
        }
        let ordered = java_order(&self.whitelist, |user| hyphenated(user.uuid));
        let entries = ordered.into_iter().map(|user| {
            let mut fields = user.fields();
            fields.extend(user.extra.clone());
            fields
        });
        self.writer
            .file(self.dir.join("whitelist.json"), render(entries));
    }

    /// The level of each operator.
    pub fn operators(&self) -> HashMap<u128, u8> {
        let levels = self.ops.iter().map(|op| (op.user.uuid, op.level));
        levels.collect()
    }
}

/// The players of the lists are not for the logs of the game.
impl fmt::Debug for Lists {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Lists").finish_non_exhaustive()
    }
}

impl Access for Lists {
    fn profile(&mut self, name: &str) -> Option<(u128, String)> {
        let known = self.cache.get(name);
        if !self.online_mode {
            return Some(self.offline_profile(name, known));
        }
        if known.is_some() {
            return known;
        }
        // `StringUtil.isValidPlayerName`: what else there is is nobody, and is not asked.
        let valid =
            name.encode_utf16().count() <= 16 && name.chars().all(|c| c > ' ' && c < '\x7f');
        let found = self.services.get().filter(|_| valid)?;
        let (uuid, name) = found.profile_by_name(name)?;
        self.remember(uuid, &name);
        Some((uuid, name))
    }

    fn joined(&mut self, uuid: u128, name: &str, ip: IpAddr) {
        self.addresses.insert(uuid, ip);
        self.remember(uuid, name);
    }

    fn address(&self, uuid: u128) -> Option<String> {
        let ip = self.addresses.get(&uuid)?;
        Some(ip.to_canonical().to_string())
    }

    fn banned(&self, uuid: u128) -> bool {
        self.ban_of(uuid).is_some()
    }

    fn ban(&mut self, uuid: u128, name: &str, source: &str, reason: Option<&str>) {
        let entry = (Listed::new(uuid, name), Ban::new(source, reason));
        put(&mut self.bans, entry, |(user, _)| user.uuid);
        self.save_bans();
    }

    fn pardon(&mut self, uuid: u128) -> bool {
        let before = self.bans.len();
        self.bans.retain(|(user, _)| user.uuid != uuid);
        let removed = self.bans.len() != before;
        if removed {
            self.save_bans();
        }
        removed
    }

    fn bans(&self) -> Vec<Banned> {
        let ordered = java_order(&self.bans, |(user, _)| hyphenated(user.uuid));
        let active = ordered.into_iter().filter(|(_, ban)| ban.active());
        active
            .map(|(user, ban)| ban.listed_as(user.name.clone()))
            .collect()
    }

    fn ip_banned(&self, ip: &str) -> bool {
        self.ip_ban_of(ip).is_some()
    }

    fn ban_ip(&mut self, ip: &str, source: &str, reason: Option<&str>) {
        let entry = (ip.to_owned(), Ban::new(source, reason));
        put(&mut self.ip_bans, entry, |(ip, _)| ip.clone());
        self.save_ip_bans();
    }

    fn pardon_ip(&mut self, ip: &str) -> bool {
        let address = |text: &str| text.parse::<IpAddr>().map(|ip| ip.to_canonical());
        let asked = address(ip);
        let before = self.ip_bans.len();
        self.ip_bans
            .retain(|(banned, _)| banned != ip && (asked.is_err() || address(banned) != asked));
        let removed = self.ip_bans.len() != before;
        if removed {
            self.save_ip_bans();
        }
        removed
    }

    fn ip_bans(&self) -> Vec<Banned> {
        let ordered = java_order(&self.ip_bans, |(ip, _)| ip.clone());
        let active = ordered.into_iter().filter(|(_, ban)| ban.active());
        active.map(|(ip, ban)| ban.listed_as(ip.clone())).collect()
    }

    /// Why `uuid` cannot enter from `ip`, with `online` players in the world. An expired ban
    /// counts for nothing; vanilla fails the first login after it expires.
    fn refusal(&self, uuid: u128, ip: IpAddr, online: usize) -> Option<Text> {
        if let Some(ban) = self.ban_of(uuid) {
            return Some(refused("multiplayer.disconnect.banned", ban));
        }
        let op = self.operator(uuid);
        if self.whitelisting && op.is_none() && !self.listed(uuid) {
            let key = "multiplayer.disconnect.not_whitelisted";
            return Some(Text::translatable(key));
        }
        // Vanilla cuts an IPv6 address at its first colon, so that no ban of one applies.
        if let Some(ban) = self.ip_ban_of(&ip.to_canonical().to_string()) {
            return Some(refused("multiplayer.disconnect.banned_ip", ban));
        }
        let full = i64::try_from(online).unwrap_or(i64::MAX) >= self.max_players.into();
        (full && !op.is_some_and(|op| op.bypasses_limit))
            .then(|| Text::translatable("multiplayer.disconnect.server_full"))
    }

    fn op(&mut self, uuid: u128, name: &str) -> u8 {
        let level = self.op_permission_level;
        let op = Op {
            user: Listed::new(uuid, name),
            level,
            bypasses_limit: false,
        };
        put(&mut self.ops, op, |op| op.user.uuid);
        self.save_ops();
        level
    }

    fn deop(&mut self, uuid: u128) {
        self.ops.retain(|op| op.user.uuid != uuid);
        self.save_ops();
    }

    fn op_names(&self) -> Vec<String> {
        let ordered = java_order(&self.ops, |op| hyphenated(op.user.uuid));
        ordered.into_iter().map(|op| op.user.name.clone()).collect()
    }

    fn using_whitelist(&self) -> bool {
        self.whitelisting
    }

    fn set_idle_timeout(&mut self, minutes: i32) {
        let path = self.dir.join("server.properties");
        self.writer
            .property(path, "player-idle-timeout", minutes.to_string());
    }

    fn set_using_whitelist(&mut self, using: bool) {
        self.whitelisting = using;
        let properties = self.dir.join("server.properties");
        self.writer
            .property(properties, "white-list", using.to_string());
    }

    fn enforces_whitelist(&self) -> bool {
        self.enforce_whitelist
    }

    fn listed(&self, uuid: u128) -> bool {
        self.whitelist.iter().any(|user| user.uuid == uuid)
    }

    fn list(&mut self, uuid: u128, name: &str) {
        put(&mut self.whitelist, Listed::new(uuid, name), |u| u.uuid);
        self.save_whitelist();
    }

    fn unlist(&mut self, uuid: u128) {
        self.whitelist.retain(|user| user.uuid != uuid);
        self.save_whitelist();
    }

    fn listed_names(&self) -> Vec<String> {
        let ordered = java_order(&self.whitelist, |user| hyphenated(user.uuid));
        ordered.into_iter().map(|user| user.name.clone()).collect()
    }

    fn reload_whitelist(&mut self) {
        // What was just changed must be on the disk before it is read.
        self.writer.flush();
        // `StoredUserList.load` leaves the list alone without a file.
        if !self.dir.join("whitelist.json").exists() {
            return;
        }
        match read_whitelist(&self.dir) {
            Ok(whitelist) => {
                self.whitelist = whitelist;
                self.whitelist_unread = false;
            }
            Err(error) => {
                // Vanilla is left with an empty list, which the next change writes over it.
                log::warn!("Failed to load white-list: {error}");
                self.whitelist_unread = true;
            }
        }
    }
}

impl Listed {
    fn new(uuid: u128, name: &str) -> Self {
        Self {
            uuid,
            name: name.to_owned(),
            extra: Entry::new(),
        }
    }

    /// `NameAndId.appendTo`.
    fn fields(&self) -> Vec<(String, Value)> {
        vec![
            ("uuid".to_owned(), hyphenated(self.uuid).into()),
            ("name".to_owned(), self.name.clone().into()),
        ]
    }
}

/// `user`, and the fields but those read.
fn listed(entry: &Entry, read: &[&str]) -> Result<Listed, String> {
    let uuid = user(entry)?;
    let name = text(entry, "name")?.ok_or("no \"name\"")?;
    let mut extra = entry.clone();
    for key in ["uuid", "name"].iter().chain(read) {
        extra.remove(*key);
    }
    Ok(Listed { uuid, name, extra })
}

fn read_whitelist(dir: &Path) -> Result<Vec<Listed>, String> {
    let users = read(dir, "whitelist.json", |e| {
        let user = listed(e, &[])?;
        Ok((user.uuid, user))
    })?;
    Ok(keyed(users))
}

/// `HashMap.put` of the entries in turn: the last of a key wins, where the first was.
fn keyed<K: Hash + Eq, V>(entries: Vec<(K, V)>) -> Vec<V> {
    let mut at = HashMap::new();
    let mut found = Vec::new();
    for (key, value) in entries {
        match at.get(&key) {
            Some(&index) => found[index] = value,
            None => {
                at.insert(key, found.len());
                found.push(value);
            }
        }
    }
    found
}

fn put<V, K: PartialEq>(entries: &mut Vec<V>, value: V, key: impl Fn(&V) -> K) {
    let new = key(&value);
    match entries.iter_mut().find(|entry| key(entry) == new) {
        Some(entry) => *entry = value,
        None => entries.push(value),
    }
}

/// The order in which vanilla writes and names a list: that of a `HashMap` whose keys are
/// strings, UUIDs or addresses. `entries` are in the order they were put.
fn java_order<V>(entries: &[V], key: impl Fn(&V) -> String) -> Vec<&V> {
    let mut buckets = 16_u32;
    while entries.len() as u64 * 4 > u64::from(buckets) * 3 {
        buckets = buckets.saturating_mul(2);
    }
    let bucket = |entry: &&V| {
        // `String.hashCode`, then `HashMap.hash`.
        let hash = key(entry)
            .encode_utf16()
            .fold(0_u32, |h, c| h.wrapping_mul(31).wrapping_add(c.into()));
        (hash ^ (hash >> 16)) & (buckets - 1)
    };
    let mut ordered: Vec<&V> = entries.iter().collect();
    ordered.sort_by_cached_key(bucket);
    ordered
}

/// Records who was seen, and writes `usercache.json`.
impl Lists {
    fn remember(&mut self, uuid: u128, name: &str) {
        if let Some((path, content)) = self.cache.add(uuid, name) {
            self.writer.file(path, content);
        }
    }
}

fn refused(key: &str, ban: &Ban) -> Text {
    let reason = match &ban.reason {
        Some(reason) => Text::literal(reason.clone()),
        None => Text::translatable("multiplayer.disconnect.banned.reason.default"),
    };
    let message = Text::translatable(format!("{key}.reason")).arg(reason);
    let Some(expires) = ban.expires else {
        return message;
    };
    let date = java_ban_date(expires.into());
    message.append(Text::translatable(format!("{key}.expiration")).arg(date))
}

/// Whether an address can be compared to `ip`, or a ban of it never applies.
fn is_address(ip: &str) -> bool {
    ip.parse::<IpAddr>()
        .is_ok_and(|address| address.to_canonical().to_string() == ip)
}

/// Reads the entries of one list. An absent file is created empty.
fn read<K, V>(
    dir: &Path,
    name: &str,
    entry: impl Fn(&Entry) -> Result<(K, V), String>,
) -> Result<Vec<(K, V)>, String> {
    let path = dir.join(name);
    let failed = |error: String| format!("{}: {error}", path.display());
    let content = match std::fs::read_to_string(&path) {
        Ok(content) => content,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            // Never over a file that appeared since.
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .and_then(|mut file| file.write_all(b"[]"))
                .map_err(|error| failed(error.to_string()))?;
            return Ok(Vec::new());
        }
        Err(error) => return Err(failed(error.to_string())),
    };
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    // Gson reads nothing as `null`.
    if content.trim().is_empty() {
        return Ok(Vec::new());
    }
    let entries: Option<Vec<Entry>> =
        serde_json::from_str(content).map_err(|error| failed(error.to_string()))?;
    entries
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(index, e)| entry(e).map_err(|error| failed(format!("entry {index}: {error}"))))
        .collect()
}

/// A field as `getAsString` reads it.
fn text(entry: &Entry, key: &str) -> Result<Option<String>, String> {
    match entry.get(key) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(value @ (Value::Bool(_) | Value::Number(_))) => Ok(Some(value.to_string())),
        Some(_) => Err(format!("\"{key}\" is not a string")),
    }
}

/// `NameAndId.fromJson`, for the `uuid` of 36 characters that vanilla writes.
fn user(entry: &Entry) -> Result<u128, String> {
    text(entry, "name")?.ok_or("no \"name\"")?;
    let uuid = text(entry, "uuid")?.ok_or("no \"uuid\"")?;
    let groups = uuid.split('-').map(str::len);
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let canonical = groups.eq([8, 4, 4, 4, 12]) && digits.bytes().all(|b| b.is_ascii_hexdigit());
    u128::from_str_radix(&digits, 16)
        .ok()
        .filter(|_| canonical)
        .ok_or_else(|| format!("\"{uuid}\" is not a UUID"))
}

#[cfg(test)]
mod tests;
