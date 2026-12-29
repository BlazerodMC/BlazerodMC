//! What commands ask of the lists of players (`PlayerList`), which belong to the server: it
//! reads and writes their files.

use std::net::IpAddr;

use blazerod_text::Text;

/// A ban as `banlist` shows it.
pub struct Banned {
    /// The name of the player, or the address.
    pub name: String,
    pub source: String,
    pub reason: Option<String>,
}

/// `ops.json`, `whitelist.json`, the bans and `usercache.json`.
pub trait Access: std::fmt::Debug {
    /// `UserNameToIdResolver.get`: the UUID and the name of `name`, online or not.
    fn profile(&mut self, name: &str) -> Option<(u128, String)>;
    /// A player entered the world.
    fn joined(&mut self, uuid: u128, name: &str, ip: IpAddr);
    /// Where a player who entered connects from, as `ban-ip` writes it.
    fn address(&self, uuid: u128) -> Option<String>;
    fn banned(&self, uuid: u128) -> bool;
    fn ban(&mut self, uuid: u128, name: &str, source: &str, reason: Option<&str>);
    /// Removes the ban, expired or not; false if there is none.
    fn pardon(&mut self, uuid: u128) -> bool;
    fn bans(&self) -> Vec<Banned>;
    fn ip_banned(&self, ip: &str) -> bool;
    fn ban_ip(&mut self, ip: &str, source: &str, reason: Option<&str>);
    /// Removes every ban of this address, however it is written, or of this very text;
    /// false if there is none.
    fn pardon_ip(&mut self, ip: &str) -> bool;
    fn ip_bans(&self) -> Vec<Banned>;
    /// `canPlayerLogin`, with `online` players in the world.
    fn refusal(&self, uuid: u128, ip: IpAddr, online: usize) -> Option<Text>;
    /// Adds an operator, and returns its permission level.
    fn op(&mut self, uuid: u128, name: &str) -> u8;
    fn deop(&mut self, uuid: u128);
    fn op_names(&self) -> Vec<String>;
    /// `white-list`.
    fn using_whitelist(&self) -> bool;
    fn set_using_whitelist(&mut self, using: bool);
    /// `player-idle-timeout`, written to `server.properties`.
    fn set_idle_timeout(&mut self, minutes: i32);
    /// `enforce-whitelist`.
    fn enforces_whitelist(&self) -> bool;
    /// Whether `whitelist.json` holds `uuid`.
    fn listed(&self, uuid: u128) -> bool;
    fn list(&mut self, uuid: u128, name: &str);
    fn unlist(&mut self, uuid: u128);
    fn listed_names(&self) -> Vec<String>;
    fn reload_whitelist(&mut self);
}
