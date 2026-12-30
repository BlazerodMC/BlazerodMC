//! The number each command gives back (`Command.run`), which vanilla counts and reads in
//! its own ways for each.

use std::collections::BTreeSet;
use std::net::IpAddr;

use blazerod_text::Text;
use blazerod_world::save::GameType;

use crate::game::Game;
use crate::game::access::{Access, Banned};
use crate::game::movement::tests::{arrive, world};

/// The lists of players, kept in memory.
#[derive(Debug, Default)]
struct Lists {
    banned: BTreeSet<u128>,
    ips: BTreeSet<String>,
    listed: BTreeSet<u128>,
    whitelist: bool,
}

impl Access for Lists {
    fn profile(&mut self, name: &str) -> Option<(u128, String)> {
        Some((100 + name.len() as u128, name.to_owned()))
    }
    fn joined(&mut self, _: u128, _: &str, _: IpAddr) {}
    fn address(&self, uuid: u128) -> Option<String> {
        // Two players behind one address.
        (uuid < 100).then(|| "10.0.0.1".to_owned())
    }
    fn banned(&self, uuid: u128) -> bool {
        self.banned.contains(&uuid)
    }
    fn ban(&mut self, uuid: u128, _: &str, _: &str, _: Option<&str>) {
        self.banned.insert(uuid);
    }
    fn pardon(&mut self, uuid: u128) -> bool {
        self.banned.remove(&uuid)
    }
    fn bans(&self) -> Vec<Banned> {
        self.banned
            .iter()
            .map(|uuid| entry(uuid.to_string()))
            .collect()
    }
    fn ip_banned(&self, ip: &str) -> bool {
        self.ips.contains(ip)
    }
    fn ban_ip(&mut self, ip: &str, _: &str, _: Option<&str>) {
        self.ips.insert(ip.to_owned());
    }
    fn pardon_ip(&mut self, ip: &str) -> bool {
        self.ips.remove(ip)
    }
    fn ip_bans(&self) -> Vec<Banned> {
        self.ips.iter().map(|ip| entry(ip.clone())).collect()
    }
    fn refusal(&self, _: u128, _: IpAddr, _: usize) -> Option<Text> {
        None
    }
    fn op(&mut self, _: u128, _: &str) -> u8 {
        4
    }
    fn deop(&mut self, _: u128) {}
    fn op_names(&self) -> Vec<String> {
        Vec::new()
    }
    fn using_whitelist(&self) -> bool {
        self.whitelist
    }
    fn set_using_whitelist(&mut self, using: bool) {
        self.whitelist = using;
    }
    fn set_idle_timeout(&mut self, _: i32) {}
    fn enforces_whitelist(&self) -> bool {
        false
    }
    fn listed(&self, uuid: u128) -> bool {
        self.listed.contains(&uuid)
    }
    fn list(&mut self, uuid: u128, _: &str) {
        self.listed.insert(uuid);
    }
    fn unlist(&mut self, uuid: u128) {
        self.listed.remove(&uuid);
    }
    fn listed_names(&self) -> Vec<String> {
        self.listed.iter().map(u128::to_string).collect()
    }
    fn reload_whitelist(&mut self) {}
}

fn entry(name: String) -> Banned {
    Banned {
        name,
        source: "Server".to_owned(),
        reason: None,
    }
}

/// Two players.
fn two() -> Game {
    let (mut game, _) = world(GameType::Creative, &[]);
    arrive(&mut game, GameType::Creative, 2);
    game.set_access(Box::<Lists>::default());
    game
}

fn check(game: &mut Game, lines: &[(&str, Option<i32>)]) {
    for &(line, result) in lines {
        let said = game.run_console(line, false);
        assert_eq!(said.result, result, "{line}: {:?}", said.lines);
    }
}

#[test]
fn what_is_said_counts_those_who_are_told() {
    let mut game = two();
    let seed = game.world_seed() as i32;
    check(
        &mut game,
        &[
            ("help say", Some(1)),
            ("help whitelist", Some(6)),
            ("list", Some(2)),
            ("list uuids", Some(2)),
            ("seed", Some(seed)),
            ("say hi", Some(1)),
            ("me waves", Some(1)),
            ("msg @a hi", Some(2)),
            ("tellraw @a \"x\"", Some(2)),
            ("title @a title \"x\"", Some(2)),
            (
                "playsound minecraft:entity.pig.ambient master @a 0 -60 0 1000",
                Some(2),
            ),
            ("stopsound @a", Some(2)),
            ("particle flame 0 -60 0", Some(2)),
            ("nothing of the kind", None),
        ],
    );
}

#[test]
fn what_is_done_to_players_counts_them_or_what_they_gained() {
    let mut game = two();
    check(
        &mut game,
        &[
            ("give @a stone 3", Some(2)),
            ("clear @a stone 0", Some(6)),
            ("clear @a stone", Some(6)),
            ("clear @a stone", None),
            ("give p1 diamond_sword", Some(1)),
            ("enchant p1 sharpness", Some(1)),
            ("experience add @a 5 points", Some(2)),
            ("experience query p1 points", Some(5)),
            ("experience set p1 3 levels", Some(1)),
            ("experience query p1 levels", Some(3)),
            ("gamemode survival @a", Some(2)),
            // Nothing to change is no failure.
            ("gamemode survival @a", Some(0)),
            ("gamemode creative p2", Some(1)),
            ("defaultgamemode creative", Some(0)),
            ("spawnpoint @a", Some(2)),
            ("setworldspawn", Some(1)),
            ("tp @a 0 -60 0", Some(2)),
            ("tp p1 p2", Some(1)),
            ("rotate p1 10 10", Some(1)),
        ],
    );
}

#[test]
fn what_is_done_to_entities_and_blocks_counts_them() {
    let mut game = two();
    check(
        &mut game,
        &[
            ("summon cow 3 -60 3 {NoAI:1b}", Some(1)),
            ("summon cow 4 -60 3 {NoAI:1b}", Some(1)),
            ("tag @e[type=cow] add a", Some(2)),
            ("tag @e[type=cow] add b", Some(2)),
            ("tag @e[type=cow] list", Some(2)),
            ("tag @e[type=cow] remove b", Some(2)),
            ("tag @e[type=cow] remove b", None),
            ("effect give @e[type=cow] speed", Some(2)),
            ("effect clear @e[type=cow] speed", Some(2)),
            ("effect give @e[type=cow] speed", Some(2)),
            ("effect clear @e[type=cow]", Some(2)),
            ("damage @e[type=cow,limit=1] 1", Some(1)),
            ("attribute p1 scale base set 1.5", Some(1)),
            ("attribute p1 scale get", Some(1)),
            ("attribute p1 scale get 10", Some(15)),
            ("attribute p1 scale base get 4", Some(6)),
            ("attribute p1 scale modifier add x:y 0.5 add_value", Some(1)),
            ("attribute p1 scale modifier value get x:y 10", Some(5)),
            ("attribute p1 scale modifier remove x:y", Some(1)),
            ("attribute p1 scale base reset", Some(1)),
            ("setblock 3 -60 3 stone", Some(1)),
            ("fill 5 -60 5 6 -60 6 stone", Some(4)),
            ("clone 5 -60 5 6 -60 6 8 -60 8", Some(4)),
            ("kill @e[type=cow]", Some(2)),
        ],
    );
}

#[test]
fn what_is_set_gives_back_the_value() {
    let mut game = two();
    check(
        &mut game,
        &[
            ("difficulty peaceful", Some(0)),
            ("difficulty", Some(0)),
            ("difficulty hard", Some(0)),
            ("difficulty", Some(3)),
            ("setidletimeout 7", Some(7)),
            ("setidletimeout 0", Some(0)),
            ("gamerule block_drops false", Some(0)),
            ("gamerule block_drops", Some(0)),
            ("gamerule block_drops true", Some(1)),
            ("gamerule random_tick_speed 5", Some(5)),
            ("gamerule random_tick_speed", Some(5)),
            ("time set 30000", Some(30000)),
            ("time add 5", Some(30005)),
            ("time query time", Some(30005)),
            ("time pause", Some(1)),
            ("time rate 2", Some(1)),
            ("time resume", Some(1)),
            ("time set day", Some(49000)),
            ("time query day", Some(1000)),
            ("time query day repetition", Some(2)),
            ("weather rain", Some(-1)),
            ("weather clear 40", Some(40)),
            ("weather thunder 50", Some(50)),
            ("worldborder set 100", Some(-59_999_868)),
            ("worldborder add 10", Some(10)),
            ("worldborder get", Some(110)),
            ("worldborder center 5 5", Some(0)),
            ("worldborder damage amount 2", Some(2)),
            ("worldborder damage buffer 3", Some(3)),
            ("worldborder warning distance 4", Some(4)),
            ("worldborder warning time 100", Some(100)),
            ("random value 7..7", None),
            ("random reset x:y", Some(1)),
            ("random reset *", Some(1)),
        ],
    );
    let drawn = game.run_console("random value 5..6", false).result;
    assert!(matches!(drawn, Some(5 | 6)), "{drawn:?}");
    let rolled = game.run_console("random roll 5..6", false).result;
    assert!(matches!(rolled, Some(5 | 6)), "{rolled:?}");
}

#[test]
fn the_time_is_wrapped_and_the_clock_of_the_level_read() {
    let mut game = two();
    for _ in 0..3 {
        game.tick();
    }
    let ticks = i32::try_from(game.time).unwrap();
    check(&mut game, &[("time query gametime", Some(ticks))]);
}

#[test]
fn what_changes_the_lists_counts_those_it_applies_to() {
    let mut game = two();
    check(
        &mut game,
        &[
            ("whitelist add ab", Some(1)),
            ("whitelist add abc", Some(1)),
            ("whitelist list", Some(2)),
            ("whitelist on", Some(1)),
            ("whitelist off", Some(1)),
            ("whitelist reload", Some(1)),
            ("whitelist remove ab", Some(1)),
            ("op @a", Some(2)),
            ("deop @a", Some(2)),
            ("ban ab", Some(1)),
            ("ban ab", None),
            ("ban abc", Some(1)),
            ("banlist", Some(2)),
            ("pardon ab", Some(1)),
            // Both players are behind it.
            ("ban-ip 10.0.0.1", Some(2)),
            ("banlist ips", Some(1)),
            ("pardon-ip 10.0.0.1", Some(1)),
            ("ban-ip 10.9.9.9", Some(0)),
            ("kick @a", Some(2)),
            ("save-off", Some(1)),
            ("save-on", Some(1)),
            ("save-all", Some(1)),
            ("stop", Some(1)),
        ],
    );
}

/// Those which answer once something else is done.
#[test]
fn what_is_answered_later_gives_its_result_then() {
    let mut game = two();
    let said = game.run_console("save-all", false);
    assert_eq!(said.result, Some(1));
    let asked = game.take_saves_asked().remove(0);
    let mut done = crate::game::commands::ConsoleOutput::default();
    game.save_done(asked, true, &mut done);
    assert_eq!(done.result, Some(1), "{:?}", done.lines);
    let said = game.run_console("locate biome minecraft:plains", false);
    assert_eq!(said.result, None, "{:?}", said.lines);
    let job = game.take_locate_jobs().remove(0);
    let [x, y, z] = job.origin;
    // Three and four away on the ground: five.
    let found = game.located(job.request, Some(([x + 3, y, z + 4], "minecraft:plains")));
    assert_eq!(found.result, Some(5), "{:?}", found.lines);
}
